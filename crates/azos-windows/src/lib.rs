//! The calls to Windows of AzOS, one module per subject. Empty on the other systems.
#![cfg(windows)]

pub mod apps;
mod com;
pub mod desktop;
pub mod rescue;
pub mod shortcuts;
pub mod status;
pub mod system;
mod thread;
pub mod windows;
