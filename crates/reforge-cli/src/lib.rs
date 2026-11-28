//! The `reforge` command line as a library, so that integration tests can drive the dispatcher
//! with a [`core_backend::CoreBackend`] over a `Core` that has a fake engine injected. The binary
//! in `main.rs` is a thin wrapper; only `reforge-core` is a workspace dependency (FR-CLI-007).

#![expect(
	clippy::missing_errors_doc,
	clippy::must_use_candidate,
	reason = "the library exists for the binary and its tests, not as a published API"
)]

pub mod app;
pub mod args;
pub mod backend;
pub mod commands;
pub mod core_backend;
pub mod env;
pub mod exit;
pub mod handlers;
pub mod render;
