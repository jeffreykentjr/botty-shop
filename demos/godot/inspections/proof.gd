extends Node

const FILES = ["street-v1", "rally-v1", "rally-v2", "rally-offset"]
const PARTS = ["Body", "Front", "WheelFL", "WheelFR", "WheelRL", "WheelRR"]
const CAMERA_POSITION = Vector3(-5.6, 3.0, -6.7)
const CAMERA_TARGET = Vector3(0, 0.68, 0)
const SINGLE_SPAN = 5.4

var view := SubViewport.new()
var studio := Node3D.new()
var camera := Camera3D.new()
var output: String
var errors: Array[String] = []
var reports := {}
var captures := {}

func _ready() -> void:
    run.call_deferred()

func check(ok: bool, message: String) -> void:
    if not ok:
        errors.append(message)
        push_error(message)

func xyz(v: Vector3) -> Array:
    return [v.x, v.y, v.z]

func vec(data: Array) -> Vector3:
    return Vector3(data[0], data[1], data[2])

func begin_studio() -> void:
    view.size = Vector2i(1080, 700)
    view.own_world_3d = true
    view.render_target_update_mode = SubViewport.UPDATE_ALWAYS
    view.msaa_3d = Viewport.MSAA_4X
    add_child(view)
    view.add_child(studio)
    var world := WorldEnvironment.new()
    var env := Environment.new()
    env.background_mode = Environment.BG_COLOR
    env.background_color = Color("#84969f")
    env.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
    env.ambient_light_color = Color("#ecf2fc")
    env.ambient_light_energy = 0.75
    world.environment = env
    studio.add_child(world)
    var ground := MeshInstance3D.new()
    var plane := PlaneMesh.new()
    plane.size = Vector2(200, 200)
    ground.mesh = plane
    var finish := StandardMaterial3D.new()
    finish.albedo_color = Color("#7a8d96")
    finish.roughness = 0.93
    ground.material_override = finish
    ground.position.y = -0.012
    studio.add_child(ground)
    var key := DirectionalLight3D.new()
    key.light_color = Color("#fff3dd")
    key.light_energy = 1.12
    key.shadow_enabled = true
    studio.add_child(key)
    key.look_at(Vector3(0.65, -1, 0.4), Vector3.UP)
    var rim := DirectionalLight3D.new()
    rim.light_energy = 0.42
    rim.light_color = Color("#c6dffa")
    studio.add_child(rim)
    rim.look_at(Vector3(-0.4, -0.65, -1), Vector3.UP)
    studio.add_child(camera)
    camera.position = CAMERA_POSITION
    camera.look_at(CAMERA_TARGET, Vector3.UP)
    camera.projection = Camera3D.PROJECTION_ORTHOGONAL
    camera.keep_aspect = Camera3D.KEEP_WIDTH
    camera.size = SINGLE_SPAN
    camera.make_current()

func capture(name_stem: String, sources: Array) -> void:
    for frame in 3:
        await RenderingServer.frame_post_draw
    var image := view.get_texture().get_image()
    check(image != null and image.get_size() == view.size, "Missing viewport image for " + name_stem)
    var file := "godot-" + name_stem + ".png"
    check(image.save_png(output.path_join(file)) == OK, "Could not save " + file)
    captures[file] = {
        "sha256": FileAccess.get_sha256(output.path_join(file)),
        "sources": sources,
        "size_px": [view.size.x, view.size.y],
        "horizontal_span_m": camera.size,
    }

# Use actual imported vertices, including node transforms. Rotating a local AABB
# alone would overstate the extents of curved or sloped geometry.
func bounds_of(parts: Array) -> AABB:
    var bounds := AABB()
    var started := false
    for part: MeshInstance3D in parts:
        for surface in part.mesh.get_surface_count():
            var vertices: PackedVector3Array = part.mesh.surface_get_arrays(surface)[Mesh.ARRAY_VERTEX]
            for vertex in vertices:
                var point := part.global_transform * vertex
                if started:
                    bounds = bounds.expand(point)
                else:
                    bounds = AABB(point, Vector3.ZERO)
                    started = true
    return bounds

func find_parts(root: Node3D) -> Dictionary:
    var result := {}
    for label: String in PARTS:
        var found := root.find_children(label, "MeshInstance3D", true, false)
        check(found.size() == 1, "Expected one mesh named " + label + " in " + str(root.name))
        if found.size() == 1:
            result[label] = found[0]
    return result

func paint_slot(body: MeshInstance3D) -> int:
    var matches: Array[int] = []
    for surface in body.mesh.get_surface_count():
        var mat := body.get_active_material(surface)
        if mat != null and mat.resource_name == "BodyPaint":
            matches.append(surface)
    check(matches.size() == 1, "Expected one BodyPaint surface on Body")
    return matches[0] if matches.size() == 1 else -1

func test_paint(first: MeshInstance3D, second: MeshInstance3D, slot: int) -> Dictionary:
    var original := first.get_active_material(slot) as StandardMaterial3D
    var other_original := second.get_active_material(slot) as StandardMaterial3D
    var old_color := original.albedo_color
    var same_input := original == other_original
    var local := original.duplicate() as StandardMaterial3D
    local.albedo_color = Color("#8655d9")
    first.set_surface_override_material(slot, local)
    var isolated := second.get_active_material(slot) == other_original and other_original.albedo_color == old_color
    check(same_input and isolated and first.get_active_material(slot) == local and local != other_original and local.albedo_color != old_color, "Per-instance repaint did not isolate BodyPaint")
    return {"surface": slot, "shared_before": same_input, "untouched_second_instance": isolated,
        "first_color_after_godot_rgba": local.albedo_color.to_html(), "second_color_before_and_after_godot_rgba": old_color.to_html()}

func test_motion(parts: Dictionary, sibling: Dictionary) -> Dictionary:
    var wheel_report := {}
    for name_: String in ["WheelFL", "WheelFR", "WheelRL", "WheelRR"]:
        var wheel: MeshInstance3D = parts[name_]
        var other: MeshInstance3D = sibling[name_]
        var old := wheel.transform
        var untouched := other.transform
        var pivot := wheel.global_position
        var mesh_center := bounds_of([wheel]).get_center()
        var hub_error := mesh_center.distance_to(pivot)
        check(hub_error < 0.002, "Wheel mesh is off its rotation centre on " + name_)
        var vertices: PackedVector3Array = wheel.mesh.surface_get_arrays(0)[Mesh.ARRAY_VERTEX]
        var probe := Vector3.ZERO
        for vertex in vertices:
            if Vector2(vertex.y, vertex.z).length_squared() > Vector2(probe.y, probe.z).length_squared():
                probe = vertex
        var initial := wheel.to_global(probe)
        var steer := deg_to_rad(22.0) if name_.begins_with("WheelF") else 0.0
        wheel.basis = old.basis * Basis(Vector3.UP, steer) * Basis(Vector3.RIGHT, deg_to_rad(67))
        var arc_chord := initial.distance_to(wheel.to_global(probe))
        var drift := pivot.distance_to(wheel.global_position)
        var still := other.transform.is_equal_approx(untouched)
        check(drift < 0.00001 and arc_chord > 0.05 and still, "Wheel motion or instance isolation failed on " + name_)
        wheel_report[name_] = {"pivot_m": xyz(pivot), "steer_deg": rad_to_deg(steer), "spin_deg": 67,
            "pivot_displacement_m": drift, "wheel_center_to_pivot_m": hub_error, "mesh_vertex_chord_m": arc_chord, "sibling_transform_unchanged": still}
        wheel.transform = old
    return wheel_report

func run_asset(label: String) -> void:
    var path := "res://assets/" + label + ".glb"
    var input_hash := FileAccess.get_sha256(path)
    var packed := ResourceLoader.load(path, "PackedScene") as PackedScene
    check(packed != null, label + " did not import as a PackedScene")
    if packed == null:
        return
    var first := packed.instantiate() as Node3D
    var second := packed.instantiate() as Node3D
    studio.add_child(first)
    studio.add_child(second)
    second.hide()
    var parts := find_parts(first)
    var sibling := find_parts(second)
    if parts.size() != PARTS.size() or sibling.size() != PARTS.size():
        first.free()
        second.free()
        return
    var full := bounds_of(parts.values())
    var front := bounds_of([parts.Front])
    var fl: MeshInstance3D = parts.WheelFL
    var fr: MeshInstance3D = parts.WheelFR
    var rl: MeshInstance3D = parts.WheelRL
    var rr: MeshInstance3D = parts.WheelRR
    var axle_front := (fl.global_position + fr.global_position) / 2
    var axle_rear := (rl.global_position + rr.global_position) / 2
    var faces_minus_z := axle_front.z < axle_rear.z and front.get_center().z < full.get_center().z and fl.global_position.x < fr.global_position.x
    check(faces_minus_z, label + " does not face -Z with FL on its left")
    var slot := paint_slot(parts.Body)
    if slot < 0:
        first.free()
        second.free()
        return
    var motion := test_motion(parts, sibling)
    await capture(label, [input_hash])
    var paints := test_paint(parts.Body, sibling.Body, slot)
    if label == "rally-v2":
        var side := camera.global_basis.x.normalized() * 2.45
        first.position = -side
        second.position = side
        second.show()
        camera.size = 10.5
        view.size = Vector2i(1080, 460)
        await capture("paint-isolation", [input_hash, input_hash])
        camera.size = SINGLE_SPAN
        view.size = Vector2i(1080, 700)
    reports[label] = {"input_sha256": input_hash, "godot_resource_type": packed.get_class(), "instance_count": 2,
        "aabb_min_m": xyz(full.position), "aabb_max_m": xyz(full.end), "dimensions_xyz_m": xyz(full.size),
        "front_center_m": xyz(front.get_center()), "front_minus_z": faces_minus_z,
        "wheelbase_z_m": axle_rear.z - axle_front.z, "parts": PARTS, "wheel_motion": motion, "paint": paints}
    first.free()
    second.free()

func compare_pixels() -> Dictionary:
    var before := Image.load_from_file(output.path_join("godot-rally-v2.png"))
    var after := Image.load_from_file(output.path_join("godot-rally-offset.png"))
    before.convert(Image.FORMAT_RGB8)
    after.convert(Image.FORMAT_RGB8)
    var first := before.get_data()
    var second := after.get_data()
    var size := before.get_size()
    var changed := 0
    var minimum := Vector2i(size.x, size.y)
    var maximum := Vector2i(-1, -1)
    for y in size.y:
        for x in size.x:
            var start := 3 * (y * size.x + x)
            var delta := maxi(absi(first[start] - second[start]), maxi(absi(first[start + 1] - second[start + 1]), absi(first[start + 2] - second[start + 2])))
            if delta > 16:
                changed += 1
                minimum = minimum.min(Vector2i(x, y))
                maximum = maximum.max(Vector2i(x, y))
    check(changed > 2000, "Control and baseline do not differ visibly in the fixed view")
    return {"max_rgb_delta_threshold_8bit": 16, "changed_pixels_above_threshold": changed,
            "total_pixels": size.x * size.y, "changed_bounds_inclusive_px": [minimum.x, minimum.y, maximum.x, maximum.y]}

func run() -> void:
    var args := OS.get_cmdline_user_args()
    if args.size() != 2 or args[0] != "--out":
        push_error("Pass -- --out <absolute directory>")
        get_tree().quit(2)
        return
    output = args[1]
    begin_studio()
    for label: String in FILES:
        await run_asset(label)
    var comparison := {}
    if reports.has("rally-v2") and reports.has("rally-offset"):
        var deltas := {}
        for wheel: String in ["WheelFL", "WheelFR", "WheelRL", "WheelRR"]:
            var shift := vec(reports["rally-offset"].wheel_motion[wheel].pivot_m) - vec(reports["rally-v2"].wheel_motion[wheel].pivot_m)
            var expected := Vector3(-0.55, 0, 0) if wheel == "WheelFL" else Vector3.ZERO
            check(shift.distance_to(expected) < 0.0001, "Unexpected offset control transform on " + wheel)
            deltas[wheel] = xyz(shift)
        comparison = {"control": "rally-offset", "baseline": "rally-v2", "imported_pivot_deltas_m": deltas, "fixed_view_difference": compare_pixels()}
    var report := {"harness_sha256": FileAccess.get_sha256("res://proof.gd"), "godot_build_hash": Engine.get_version_info().hash, "godot": Engine.get_version_info().string, "display_driver": DisplayServer.get_name(),
        "renderer": RenderingServer.get_current_rendering_method(), "device": RenderingServer.get_video_adapter_name(),
        "camera": {"position_m": xyz(CAMERA_POSITION), "target_m": xyz(CAMERA_TARGET), "projection": "orthographic"},
        "assets": reports, "renders": captures, "offset_control": comparison, "errors": errors}
    var file := FileAccess.open(output.path_join("evidence.json"), FileAccess.WRITE)
    file.store_string(JSON.stringify(report, "  ") + "\n")
    file.close()
    print("Botty Shop Godot proof: ", reports.size(), " assets, ", captures.size(), " captures, ", errors.size(), " errors")
    get_tree().quit(0 if errors.is_empty() else 1)
