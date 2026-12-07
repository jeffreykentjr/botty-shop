# Environment variables

## Read by the binary

| Variable | Used for |
| --- | --- |
| `BOTTY_SHOP_SIGNER` | The key that signs writes that record no author or observer, such as `init`, `propose`, `publish` and `trust`. `--signer` overrides it. A write without either is refused with `unsigned-write`. `init` pins this signer as the project's release manager. |
| `BOTTY_SHOP_KEYS` | The directory holding signing keys. Without it, keys live in `$XDG_CONFIG_HOME/botty-shop/keys` when `XDG_CONFIG_HOME` is an absolute path, else `$HOME/.config/botty-shop/keys`. It must be outside the project (`keys-inside-project`). |
| `XDG_CONFIG_HOME`, `HOME` | Locate the default keys directory, as above. |
| `PATH` | Finds `node`, which must be Node.js 22.12 or later (`node-not-found`, `node-too-old`). |

An MCP server reads these from the environment its client starts it with; see [Use from an agent](mcp.md).

## Read by repository scripts and tests

These matter only in a checkout, for the scripts in `tools/`, the suites in `tests/` and the demos.

| Variable | Read by | Used for |
| --- | --- | --- |
| `BOTTY_SHOP_BIN` | `tools/*.py`, `tests/*.py` | The `botty-shop` binary to run. Default: the checkout's `target/debug/botty-shop` if it exists, else `botty-shop` on PATH; `tools/drive.py --project` uses `botty-shop` on PATH. |
| `BOTTY_SHOP_PACKAGER` | `tools/package_car.py` | The key that signs a package load; `--packager` overrides it. |
| `GODOT_BIN` | `tools/package_car.py`, `tools/check.py`, `tests/packages.py`, `tests/supplier.py` | The Godot 4.7 executable. Default: `godot` on PATH. |
| `BLENDER_BIN` | `tools/coachworks/arch_plate.py`, `tools/check.py`, `tests/blender_order.py` | The Blender executable. Default: `blender` on PATH. |
| `CHROMIUM_PATH` | `demos/web/drive-test.mjs`, `demos/web/shelf-test.mjs`, `demos/web/capture-workshop.mjs`, `tools/three/probe.mjs` | The Chromium the headless browser checks drive. Default: `chromium-browser`; `probe.mjs` also tries `chromium` and `google-chrome`. |
| `RECORD_DRIVE` | `demos/web/drive-test.mjs` | When set, record the drive test's captures and `evidence/drive.json`. |
| `CAPTURE_SHELF` | `demos/web/shelf-test.mjs` | When set, redraw `book/src/figures/van-exploded.png`. |
| `BOTTY_SHOP_TRACES` | `tests/release_guard.rs` | A directory for the test's two review traces; `tools/verify.py runs` sets it and validates them with Dive. |

The test suites set `BOTTY_SHOP_KEYS` and `BOTTY_SHOP_SIGNER` to temporary values through `tools/keys.py`, so they never touch your own keys.
