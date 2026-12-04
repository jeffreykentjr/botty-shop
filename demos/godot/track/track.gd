extends Node3D

const TrackPhysics = preload("res://contact_track.gd")
var physics: TrackPhysics
var car: Node3D
var wheels: Array[Node3D] = []
var wheel_bases: Array[Basis] = []
var camera: Camera3D
var label := Label.new()
var paint_materials: Array[StandardMaterial3D] = []
var speed := 0.0
var spin := 0.0
var paint_index := 0
var edition := ""
var test_output := ""
var source_digest := ""
var steps := 0

func box(size: Vector3, pos: Vector3, color: Color) -> void:
    var mesh := MeshInstance3D.new()
    var shape := BoxMesh.new()
    shape.size = size
    mesh.mesh = shape
    var material := StandardMaterial3D.new()
    material.albedo_color = color
    mesh.material_override = material
    mesh.position = pos
    add_child(mesh)

func road(w:float,d:float,x:float,z:float,yaw:float,color:Color,y:float) -> void:
    box(Vector3(w,.015,d),Vector3(x,y,z),color)
    (get_child(-1) as Node3D).rotation.y = yaw

func draw_circuit() -> void:
    var plan: Dictionary = JSON.parse_string(FileAccess.get_file_as_string("res://circuit.json"))
    var route: Array = plan.centerline_xz
    for i in range(1,route.size()):
        var a := Vector2(route[i-1][0],route[i-1][1])
        var b := Vector2(route[i][0],route[i][1])
        var diff := b-a
        var mid := (a+b)*.5
        var yaw := atan2(diff.x,diff.y)
        var width := float(plan.route_width_m)
        road(width,diff.length()+2,mid.x,mid.y,yaw,Color("#42494b"),-.001)
        var blocks := ceili(diff.length()/2)
        for j in blocks:
            for side in [-1,1]:
                var pos := a.lerp(b,(j+.5)/blocks)+Vector2(diff.y,-diff.x).normalized()*float(side)*width/2
                road(.30,diff.length()/blocks+.03,pos.x,pos.y,yaw,Color("#eee1c6") if j%2 else Color("#bc604c"),.014)
    road(plan.paddock_size_m[0],plan.paddock_size_m[1],plan.paddock_xz[0],plan.paddock_xz[1],0,Color("#697271"),-.003)
    for z in range(-31,39,5):
        road(4.8,.11,21.5,z,0,Color("#efd9a7"),.01)
    for i in 8:
        for j in 2:
            road(.99,.57,plan.finish_xz[0]+i-3.5,plan.finish_xz[1]+j*.57,0,Color("#ece5d4") if (i+j)%2 else Color("#252e32"),.028)

var sun := DirectionalLight3D.new()
var env := Environment.new()

func _ready() -> void:
    var source := ProjectSettings.globalize_path("res://../../../evidence/cars/rally-v2.glb").simplify_path()
    var arguments := OS.get_cmdline_user_args()
    if FileAccess.file_exists("res://recipe.json"):
        var loader = preload("res://package_loader.gd")
        if "--inventory" in arguments:
            print("INVENTORY ",JSON.stringify(loader.inventory()))
            get_tree().quit()
            return
        var loaded: Dictionary = loader.load_car()
        if loaded.is_empty():
            push_error("Could not resolve packaged car")
            get_tree().quit(1)
            return
        car = loaded.model
        edition = loaded.receipt.edition
        source_digest = loaded.receipt.selected_sha256
        print("LOAD ",JSON.stringify(loaded.receipt))
    else:
        if arguments.size() > 0:
            source = arguments[0]
        if arguments.size() == 2:
            test_output = arguments[1]
        source_digest = FileAccess.get_sha256(source)
        var document := GLTFDocument.new()
        var state := GLTFState.new()
        if document.append_from_file(source,state) != OK:
            push_error("Could not load delivery " + source)
            get_tree().quit(1)
            return
        car = document.generate_scene(state) as Node3D
        edition = source.get_file().get_basename()
    camera = Camera3D.new()
    physics = TrackPhysics.new()
    add_child(car)
    var parked := car.duplicate() as Node3D
    add_child(parked)
    add_child(physics)
    physics.setup(car,parked)
    for role in ["WheelFL","WheelFR","WheelRL","WheelRR"]:
        var hub := car.find_child(role,true,false) as Node3D
        if not hub:
            var rim := car.find_child(role+"__Rim",true,false) as Node3D
            var tire := car.find_child(role+"__Tire",true,false) as Node3D
            if rim and tire:
                hub = Node3D.new()
                car.add_child(hub)
                hub.name = role
                hub.global_transform = rim.global_transform
                rim.reparent(hub,true)
                tire.reparent(hub,true)
        if not hub:
            push_error("Missing wheel occurrence " + role)
            get_tree().quit(1)
            return
        wheels.append(hub)
        wheel_bases.append(hub.basis)
    var body := car.find_child("Body",true,false)
    if not body:
        push_error("Missing body occurrence")
        get_tree().quit(1)
        return
    var meshes := body.find_children("*","MeshInstance3D",true,false)
    if body is MeshInstance3D:
        meshes.append(body)
    for mesh: MeshInstance3D in meshes:
        for i in mesh.mesh.get_surface_count():
            var original := mesh.get_active_material(i) as StandardMaterial3D
            if original and original.resource_name in ["BodyPaint","colormap"]:
                var local := original.duplicate() as StandardMaterial3D
                mesh.set_surface_override_material(i,local)
                paint_materials.append(local)
    box(Vector3(150,0.2,150),Vector3(0,-0.13,0),Color("#94a28b"))
    box(Vector3(36,.06,82),Vector3(0,-.03,0),Color("#475455"))
    for z in range(-40,41,4):
        box(Vector3(.14,.03,2),Vector3(-6,.01,z),Color("#ead49a"))
        for x in [-18,18]:
            box(Vector3(.3,.11,4),Vector3(x,.05,z),Color("#c97b55") if z%8 else Color("#ead49a"))

    draw_circuit()
    add_child(sun)
    sun.rotation_degrees = Vector3(-55,-23,0)
    sun.light_energy = 1.8
    var world := WorldEnvironment.new()
    env.background_mode = Environment.BG_COLOR
    env.background_color = Color("#b9cfd1")
    env.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
    env.ambient_light_color = Color("#fff0d6")
    env.ambient_light_energy = 1.1
    world.environment = env
    add_child(world)
    add_child(camera)
    var hud := CanvasLayer.new()
    add_child(hud)
    hud.add_child(label)
    label.position = Vector2(16,12)
    label.add_theme_constant_override("outline_size",5)
    reset()

func reset() -> void:
    physics.reset()
    speed = 0
    spin = 0

func _unhandled_key_input(event: InputEvent) -> void:
    if event is InputEventKey and event.pressed and not event.echo:
        if event.keycode == KEY_R:
            reset()
        if event.keycode == KEY_P:
            paint()

func paint() -> void:
    for material in paint_materials:
        material.albedo_color = [Color("#f7bc69"),Color("#77bdc2"),Color("#bb6882")][paint_index%3]
    paint_index += 1

func _physics_process(dt: float) -> void:
    if wheels.size() != 4:
        return
    var throttle := Input.get_axis("ui_down","ui_up")
    var steer := Input.get_axis("ui_right","ui_left")
    if test_output:
        throttle = 1
        steer = .4
    speed = physics.drive(throttle,steer,dt)
    spin -= speed*dt/.35
    if absf(physics.player.position.x)>62 or absf(physics.player.position.z)>62:
        reset()
    for i in range(4):
        wheels[i].basis = Basis(Vector3.UP,steer*.36 if i<2 else 0.0)*wheel_bases[i]*Basis(Vector3.RIGHT,spin)
    var dusk := smoothstep(24,41,-car.global_position.x)
    env.background_color = Color("#b9cfd1").lerp(Color("#b69495"),dusk)
    sun.light_energy = 1.8-dusk*.9
    camera.position = car.to_global(Vector3(2.7,3.3,6.4))
    camera.look_at(car.to_global(Vector3(0,.7,-1)),Vector3.UP)
    label.text = "%s   •   %d km/h\nArrow keys drive and steer    P paint    R reset" % [edition,roundi(absf(speed)*3.6)]
    steps += 1
    if test_output and steps == 35:
        paint()
        if physics.player.position.distance_to(Vector3(0,0,23)) < .5 or absf(spin)<1 or paint_materials.is_empty():
            push_error("Driving rehearsal failed")
            get_tree().quit(1)
            return
        var data := {"edition":edition,"glb_sha256":source_digest,
            "godot":Engine.get_version_info().string,"wheel_count":wheels.size(),"spin_rad":spin,
            "distance_m":physics.player.position.distance_to(Vector3(0,0,23)),
            "local_paint_materials":paint_materials.size()}
        if test_output.get_extension() != "json":
            await RenderingServer.frame_post_draw
            if get_viewport().get_texture().get_image().save_png(test_output) != OK:
                get_tree().quit(1)
                return
            data["capture_sha256"] = FileAccess.get_sha256(test_output)
        var receipt := FileAccess.open(test_output.get_basename()+".json",FileAccess.WRITE)
        if not receipt:
            get_tree().quit(1)
            return
        receipt.store_string(JSON.stringify(data, "  ")+"\n")
        receipt.close()
        print("Drove ",edition," with four fitted hubs, steering, and local paint")
        get_tree().quit()
