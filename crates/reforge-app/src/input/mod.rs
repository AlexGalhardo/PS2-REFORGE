//! Input of the launcher (EPIC-013): one set of device-neutral actions that keys and pad
//! events both produce. Everything here except `dispatch` is plain Rust without Slint types.

pub mod action;
pub mod device;
pub mod dispatch;
pub mod keyboard;
pub mod pad;
pub mod pad_thread;
pub mod repeat;
