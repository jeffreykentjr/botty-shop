# Coachworks

Twelve original chassis share a shelf of 120 interchangeable rigid components. `library.json` lists each geometry source, revision, digest and measured dimensions. All Coachworks geometry is supplied under the included MIT license.

Use `python3 tools/coachworks.py prepare panel-van my-van` from the root for an editable kit. Rebuild meshes with the locked dependencies from `npm ci --prefix demos/web` and `npm ci --prefix geometry`, then run `node tools/coachworks/build.mjs`. After `cargo build --locked`, run `python3 tools/coachworks.py build` to resolve and export the twelve reference cars. The script keeps the original release record when a rebuild is identical. Regenerate the stock plates with `python3 tools/coachworks/plates.py` using NumPy and Pillow.
