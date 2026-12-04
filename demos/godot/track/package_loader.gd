extends RefCounted

static func inventory() -> Dictionary:
    var result := {}
    var dir := DirAccess.open("res://")
    for file in dir.get_files():
        result[file] = FileAccess.get_sha256("res://"+file)
    return result

static func load_car() -> Dictionary:
    var recipe: Dictionary = JSON.parse_string(FileAccess.get_file_as_string("res://recipe.json"))
    var selected := "requested.car"
    var reason := ""
    if not FileAccess.file_exists("res://"+selected):
        reason = "requested resource missing"
        selected = "fallback.car"
    var path := "res://"+selected
    var bytes := FileAccess.get_file_as_bytes(path)
    var document := GLTFDocument.new()
    var state := GLTFState.new()
    state.create_animations = recipe.options.create_animations
    if bytes.is_empty() or document.append_from_buffer(bytes,"res://",state) != OK:
        return {}
    var model := document.generate_scene(state)
    if not model:
        return {}
    var hash_ctx := HashingContext.new()
    hash_ctx.start(HashingContext.HASH_SHA256)
    hash_ctx.update(bytes)
    var receipt := {"edition":recipe.edition,"candidate":recipe.candidate,
        "requested_sha256":recipe.glb_sha256,"selected_resource":selected,
        "selected_sha256":hash_ctx.finish().hex_encode(),"fallback_reason":reason,
        "recipe_sha256":FileAccess.get_sha256("res://recipe.json")}
    return {"model":model,"receipt":receipt}
