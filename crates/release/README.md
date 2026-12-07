# botty-release

The release rule at the core of [botty-shop](https://crates.io/crates/botty-shop): nothing is released unless every requirement in its policy has accepted evidence that still stands. Verus proves the rule's code, and the `botty-release` binary writes real runs as traces that are checked against the TLA+ model in the botty-shop repository.

This crate exists so botty-shop can depend on it. It makes no API stability promise; use botty-shop instead.

## Features

`weak` is a test-only fault-injection feature. It drops the guard from `Review::publish` so the verification jobs can show that Verus refuses the proof and that the traces fail validation. Never enable it in a real build.

## Verification

Verus runs through Sail 0.4.0, whose verifier matches the vstd version in botty-shop's `Cargo.lock`. From a botty-shop clone, `python3 tools/verify.py code` runs the Verus proof and the Kani checks and refreshes `evidence/verification/code.json`.

## License

MIT
