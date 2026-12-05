# Coachworks

Twelve original chassis share a shelf of 120 interchangeable rigid components. `library.json` lists each geometry source, revision, digest and measured dimensions. All Coachworks geometry is supplied under the included MIT license.

A supplier also offers the herringbone tire in two larger sizes, kept off the shelf in `supplier/`: `tire.plus-size@1` with a 53 mm taller sidewall and `tire.oversize@1` with a 138 mm taller one. `library.json` lists them under `supplier`. A prepared project offers both, with `clearance.json`, a fit plan that measures each tire's clearance to the arch above its hub. On the Panel Van the stock tire clears by 68 mm, the plus-size by 15 mm and the oversize overlaps by 70 mm.

Use `python3 tools/coachworks.py prepare panel-van my-van` from the root for an editable kit. Rebuild meshes with the locked dependencies from `npm ci --prefix demos/web` and `npm ci --prefix geometry`, then run `node tools/coachworks/build.mjs`. After `cargo build --locked`, run `python3 tools/coachworks.py build` to resolve and export the twelve reference cars. The script keeps the original release record when a rebuild is identical. Regenerate the stock plates with `python3 tools/coachworks/plates.py` using NumPy and Pillow.
