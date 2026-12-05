//! Botty Shop's release gate and review transitions, proved with Verus.
//!
//! [`support`] holds the withdrawal closure and the release gate the service
//! calls for `publish`, `coverage`, `why`, `history` and `verify`. [`model`] restates
//! `models/Release.tla` as Verus specs, and [`review`] holds the transitions
//! of one candidate's review, each proved to be the matching model action.
//! [`resolve`] maps ledger ids to the chain positions the proofs use, and
//! [`trace`] writes model states as Dive traces.
pub mod model;
pub mod resolve;
pub mod review;
pub mod support;
pub mod trace;
