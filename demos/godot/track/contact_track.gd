extends Node3D

var player: RigidBody3D
var props := {}
var initial := {}
var contacts := {}
var spawn := Vector3(0,0,23)

func rigid(id: String, mass_kg: float, planar: bool) -> RigidBody3D:
    var body := RigidBody3D.new()
    body.name = id
    body.mass = mass_kg
    body.continuous_cd = true
    body.axis_lock_linear_y = planar
    body.axis_lock_angular_x = planar
    body.axis_lock_angular_z = planar
    body.linear_damp = .18
    body.angular_damp = 2
    if planar:
        body.gravity_scale = 0
    add_child(body)
    return body

func attach_box(body: PhysicsBody3D, size: Vector3, center := Vector3.ZERO) -> void:
    var collision := CollisionShape3D.new()
    var shape := BoxShape3D.new()
    shape.size = size
    collision.shape = shape
    collision.position = center
    body.add_child(collision)

func dimensions(model: Node3D) -> AABB:
    var bounds := AABB()
    var first := true
    for mesh: MeshInstance3D in model.find_children("*","MeshInstance3D",true,false):
        var local := model.global_transform.affine_inverse() * mesh.global_transform
        var box: AABB = local * mesh.get_aabb()
        bounds = box if first else bounds.merge(box)
        first = false
    return bounds

func setup(model: Node3D, parked: Node3D) -> void:
    var bounds := dimensions(model)
    player = rigid("player",650,true)
    player.contact_monitor = true
    player.max_contacts_reported = 16
    player.body_entered.connect(func(body): contacts[String(body.name)] = true)
    attach_box(player,bounds.size,bounds.get_center())
    model.reparent(player,false)
    var floor_body := StaticBody3D.new()
    floor_body.name = "ground"
    add_child(floor_body)
    attach_box(floor_body,Vector3(146,.2,146),Vector3(0,-.1,0))
    var fixtures: Array = JSON.parse_string(FileAccess.get_file_as_string("res://course.json"))
    for item: Dictionary in fixtures:
        var pos := Vector3(item.position[0],item.position[1],item.position[2])
        var body: PhysicsBody3D
        if item.kind == "car":
            body = rigid(item.id,650,true)
            parked.reparent(body,false)
            attach_box(body,bounds.size,bounds.get_center())
        else:
            var size := Vector3(item.size[0],item.size[1],item.size[2])
            var display := MeshInstance3D.new()
            var mat := StandardMaterial3D.new()
            if item.kind == "cone":
                body = rigid(item.id,1.5,false)
                var cone := CylinderMesh.new()
                cone.top_radius = 0
                cone.bottom_radius = size.x/2
                cone.height = size.y
                display.mesh = cone
                var hull := CollisionShape3D.new()
                hull.shape = cone.create_convex_shape()
                body.add_child(hull)
                mat.albedo_color = Color("#e0873e")
            else:
                body = StaticBody3D.new()
                body.name = item.id
                add_child(body)
                var block := BoxMesh.new()
                block.size = size
                display.mesh = block
                attach_box(body,size)
                mat.albedo_color = Color("#b34d34") if item.kind=="barrier" else Color("#687b7e")
            display.material_override = mat
            body.add_child(display)
        body.position = pos
        props[item.id] = body
        initial[item.id] = pos
    reset()

func place(body: RigidBody3D, pos: Vector3) -> void:
    body.transform = Transform3D(Basis.IDENTITY,pos)
    body.linear_velocity = Vector3.ZERO
    body.angular_velocity = Vector3.ZERO
    body.sleeping = false

func reset() -> void:
    place(player,spawn)
    contacts.clear()
    for id in props:
        if props[id] is RigidBody3D:
            place(props[id],initial[id])

func drive(throttle: float, steer: float, dt: float) -> float:
    var forward := -player.basis.z
    var right := player.basis.x
    var speed := player.linear_velocity.dot(forward)
    var lateral := player.linear_velocity.dot(right)
    var drive_speed := clampf(speed+throttle*8*dt,-5,15)
    if is_zero_approx(throttle):
        drive_speed *= exp(-dt)
    player.linear_velocity = forward*drive_speed + right*lateral*exp(-10*dt)
    player.angular_velocity = Vector3(0,steer*speed*.14,0)
    return speed
