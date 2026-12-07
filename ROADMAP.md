# Roadmap

Open ideas, each with the case that should pass before it ships.

- **Corrective action.** When a second supplier kit repeats a nonconformance class, link both to the part-import rule that let the fault through, and close the action only after the revised check catches the same fault on a third kit.
- **Offline change orders.** Recompose disjoint edits from two disconnected makers on one baseline, and present conflicting selections for a maker decision.
- **Image-assisted triage.** Triage fit from rendered images, recording each miss and false alarm against measured clearance, once the Fleet kit's cars have rendered views labeled compatible, interfering or valid asymmetric.
- **Fit plans from the catalog's motion.** `inspect-fit`'s `arch-clearance` should read the steering lock and suspension travel from `motion` instead of measuring straight ahead in the tire's center plane. This ships with opening the front arches of the Coachworks Panel Van, the [demo](https://jeffreykent.dev/docs/botty-shop/demo.html) car, by at least 25 mm, so the stock tires clear at full lock. Then the stock tires pass at every hub, the plus-size tires fail, and the plan's reading matches `fit-map` at each hub.
- **Clearance across the tread.** Section each tire at stations across its width as well as in its center plane. The stock Panel Van's inboard tread passes 10 mm under the deck plate where it overhangs the arch, so this ships with a narrower deck or a plan limit for that station, and the stock van still passes.
- **Next supplier wheel.** Pin a real wheel with declared seat width, bead diameter and travel envelope, measure it front and rear, and offer the substitute only where it passed.
- **Kani through Sail.** Run the fit map and date parser harnesses with `sail verify --backend kani` once Sail's Kani backend runs in CI or a clean environment. `verify.py code` then names that runner in `code.json`, every harness passes, and the planted wrapping multiply fails at the count assertion under `--harness`.
- **Formal checks in CI.** Run `tools/verify.py` in CI once Sail, Dive and their engines install on the runner.
- **Two-site exchange.** Import another copy of a project's ledger as a union of transactions with a conflict report, so two sites, such as a studio and a supplier, can work apart and reconcile. Disjoint work must import cleanly, and the report must list rival rulings, edition-name collisions, forked service histories and released gates that no longer open on the merged review.
- **Composer in Rust.** Replace the Node glTF worker with a Rust composer. It ships with a new composer digest, byte-identical rebuilds of existing editions under the recorded composer, and a validation story to replace the Khronos validator.

Propose new ideas, or comment on these, in [GitHub issues](https://github.com/jeffreykentjr/botty-shop/issues).
