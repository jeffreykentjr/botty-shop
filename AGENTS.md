# Working on Botty Shop

Change release semantics in `crates/release` and `models/*.tla` together, then run `python3 tools/verify.py`. Exercise service behavior through both the CLI and MCP, and use released GLBs for consumer tests.

Before submitting, run `python3 tools/check.py`: fmt, clippy, the cargo tests, the Python suites in `tests/`, `uv run tools/check_english.py`, `python3 tools/check_prose.py`, `mdbook build book` and the package, bundle and receipt checks. Enable the staged spelling and prose checks with `git config core.hooksPath .githooks`.

Document maker-facing changes in the book in the same change. Run each documented command on a fresh project and paste its real output. Write American English (tire, center, catalog, license) and copy commands, identifiers, filenames and upstream notices exactly. If a caption is drawn into an image, update its generator and regenerate the figure.

Keep build output under `target/`, keep new assets and notices redistributable, and leave AI attribution trailers out of commit messages. The commit-msg hook runs the shared `ai-markers` binary (PATH or `~/.local/bin`, else the pinned `tools/bin/` copy).

No new shell scripts: port shell to Python or Rust with tests that pin its behavior; `tools/bin/ai-markers shell` (in `tools/check.py`, and in CI against the base branch) fails on shell outside `tools/shell-allowlist.txt`, which only shrinks, as does `tools/shell-allowlist.baseline`. The binary, the hook and `tools/test_ai_markers.py` are vendored by the ai-markers repository's `tools/vendor.py`; `tools/bin/ai-markers.sha256` locks all three and CI checks it.

To release, run `python3 tools/check.py --only fitmap --full` (CI maps a short parts shelf), push the version bump to `main`, wait for Shop checks to pass on that commit, then push the `vX.Y.Z` tag. `release.yml` refuses a commit whose push to `main` has not passed and does not rerun the checks.
