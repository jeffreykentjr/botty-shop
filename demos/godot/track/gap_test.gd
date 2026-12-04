extends SceneTree

func _initialize() -> void:
    call_deferred("run")

func run() -> void:
    var track := preload("res://track.tscn").instantiate()
    root.add_child(track)
    track.set_physics_process(false)
    var body: RigidBody3D = track.physics.player
    var plan: Dictionary = JSON.parse_string(FileAccess.get_file_as_string("res://circuit.json"))
    var width: float = track.physics.dimensions(track.car).size.x
    var narrow := width < float(plan.gap_m)
    body.position = Vector3(plan.gap_xz[0],0,plan.gap_xz[1]+6)
    body.linear_velocity = Vector3(0,0,-7)
    for i in 105:
        await physics_frame
        track.physics.drive(1,0,1.0/60)
    var hit: bool = track.physics.contacts.has("gate-left") or track.physics.contacts.has("gate-right")
    var crossed := body.position.z<float(plan.gap_xz[1])-2
    print(JSON.stringify({"edition":track.edition,"width_m":width,"gap_m":plan.gap_m,"contact":hit,"crossed":crossed}))
    quit(0 if hit!=narrow and crossed==narrow else 1)
