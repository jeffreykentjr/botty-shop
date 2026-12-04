# Car Kit fleet

These supplier GLBs and the color map come from Kenney Car Kit 3.1 (CC0). The source archive SHA-256 is `fac7dacac5c7874348cf19729af3ef205f3d366493edaf0a827d93f4fdf3d0c4`. Original bytes are under `source/`; the supplier notice is in LICENSE.txt. The fleet includes passenger cars, utility vehicles, tractors and five character karts. [Supplier download](https://kenney.nl/assets/car-kit)

From the checkout, run `cargo build --locked` and `python3 tools/fleet.py build` to reproduce the published GLBs and release records in `editions/`. Each release record lists fitted occurrences, pinned inputs and the normalized delivery digest. The catalog binds each car's original components. For karts the preparation step detaches the four wheel nodes and driver from the identity chassis root so they appear exactly once in the composed GLB. Each installation uses the stock supplier geometry and the shop's +Z source normalization.

To author a separate variant, run `python3 tools/fleet.py prepare sedan my-sedan`, then `botty-shop --project my-sedan propose sedan`. The project includes the supplier source, dependency pins and a catalog you can edit. The bare supplier wheel meshes in the source collection are available for authoring.
