extends SceneTree

func _initialize() -> void:
    var args := OS.get_cmdline_user_args()
    var dir := DirAccess.open(args[0])
    var pack := PCKPacker.new()
    if pack.pck_start(args[1]) != OK:
        quit(1)
        return
    for file in dir.get_files():
        if pack.add_file("res://"+file,args[0].path_join(file)) != OK:
            quit(1)
            return
    quit(0 if pack.flush() == OK else 1)
