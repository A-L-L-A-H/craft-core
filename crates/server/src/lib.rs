//! The HTTP API for craft-zero.
//!
//! The app is a [loco.rs](https://loco.rs) server whose domain comes from the
//! runtime collection registry in `craft-zero-core`: one generic CRUD surface
//! serves every collection, and the tenancy scope is applied by the query
//! layer rather than by each handler.

// The lints below are about the shape of the documentation rather than its
// content. The handlers map their errors onto HTTP responses, so an
// `# Errors` section would only repeat what the error type already says.
#![allow(clippy::missing_errors_doc, clippy::missing_panics_doc)]
// A getter that returns a value should be used, but the attribute on most of
// the accessors would be noise rather than documentation.
#![allow(clippy::must_use_candidate)]
// A `match` on an `Option` reads better than `map_or_else` where the two
// branches have very different shapes, which is the case for most of the
// handlers here.
#![allow(clippy::option_if_let_else)]
// The database and the serialiser errors are both reported the same way.
#![allow(clippy::match_same_arms)]
// The onboarding flow reads as one sequence of steps, which is clearer than
// splitting it across several functions.
#![allow(clippy::too_many_lines)]

pub mod app;
pub mod controllers;
pub mod marketplace_seed;
pub mod memberships;
pub mod middleware;
pub mod models;
pub mod references;
pub mod registry;
pub mod scope;
pub mod tasks;
pub mod views;
pub mod workers;
