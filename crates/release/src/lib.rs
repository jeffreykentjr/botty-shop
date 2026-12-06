//! Botty Shop's release check and its proofs.
//!
//! The release rule: nothing is released unless every requirement in its
//! policy has accepted evidence that still stands. Three verification jobs
//! check it (`python3 tools/verify.py design|code|runs`), and this crate
//! serves two of them.
//!
//! - Prove the code: Verus proves [`resolve`], which maps ledger ids to
//!   chain positions, [`support`], the release check the service's `publish`
//!   calls, and [`review`], one transition per action of the TLA+ model that
//!   [`model`] restates. Kani checks the service's integer code in the root
//!   crate as the other half of this job.
//! - Check real runs: [`trace`] and the `botty-release` binary write runs as
//!   Dive traces for validation against `models/Release.tla`.
pub mod model;
pub mod resolve;
pub mod review;
pub mod support;
pub mod trace;
