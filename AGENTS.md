# Working on Botty Shop

Change release semantics in `crates/release` and `models/*.tla` together, then run `python3 tools/verify.py`. Exercise service behavior through both the CLI and MCP, and use released GLBs for consumer tests.

Before submitting, run `cargo fmt --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo test --locked --workspace`, the Python suites in `tests/`, `uv run tools/check_english.py` and `mdbook build book`. Enable the staged spelling check with `git config core.hooksPath .githooks`.

Document maker-facing changes in the book in the same change. Run each documented command on a fresh project and paste its real output. Write American English (tire, center, catalog, license) and copy commands, identifiers, filenames and upstream notices exactly. If a caption is drawn into an image, update its generator and regenerate the figure.

Keep build output under `target/`, keep new assets and notices redistributable, and leave AI attribution trailers out of commit messages.
