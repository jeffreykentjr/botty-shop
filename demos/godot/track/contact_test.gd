extends SceneTree

func _initialize() -> void:
    call_deferred("run")

func check(ok: bool, message: String) -> void:
    if not ok:
        push_error(message)
        quit(1)

func run() -> void:
    var track := preload("res://track.tscn").instantiate()
    root.add_child(track)
    track.set_physics_process(false)
    var physics = track.physics
    var runs: Array = JSON.parse_string(FileAccess.get_file_as_string("res://courses.json"))
    for c: Dictionary in runs:
        physics.reset()
        var body: RigidBody3D = physics.player
        body.position = Vector3(c.start[0],c.start[1],c.start[2])
        body.rotation.y = c.yaw
        body.linear_velocity = -body.basis.z * float(c.speed)
        var prop: Node3D = physics.props.get(c.get("contact",""))
        var initial := prop.position if prop else Vector3.ZERO
        for i in range(int(c.steps)):
            await physics_frame
            physics.drive(1,0,1.0/60)
        var pos := body.position
        var velocity := body.linear_velocity
        var contacts: Dictionary = physics.contacts.duplicate()
        contacts.erase("ground")
        if c.has("contact"):
            check(contacts.has(c.contact),c.name + ": missing " + c.contact)
        else:
            check(contacts.is_empty(),c.name + ": unexpected contact")
        if c.has("push"):
            check(prop.position.distance_to(initial)>float(c.push),c.name + ": no displacement")
        if c.has("min_z"):
            check(pos.z>=float(c.min_z),c.name + ": crossed obstacle")
        if c.has("min_x"):
            check(pos.x>=float(c.min_x),c.name + ": lost lateral motion")
        if c.get("reverse",false):
            for i in range(100):
                await physics_frame
                physics.drive(-1,0,1.0/60)
            check(body.position.z>pos.z+2,c.name + ": failed to reverse")
        print(JSON.stringify({"course":c.name,"contacts":contacts.keys(),"position":str(pos),"velocity":str(velocity),"initialSpeed":c.speed}))
        await physics_frame
    quit()
