//! The calls to Windows of AzOS, one module per subject. Empty on the other systems.
#![cfg(windows)]

pub mod apps;
pub mod behind;
pub mod buttons;
mod canvas;
pub mod capture;
pub mod clock;
mod com;
pub mod desktop;
pub mod edge;
pub mod files;
pub mod media;
pub mod music;
pub mod notifications;
pub mod photos;
pub mod preview;
pub mod rescue;
pub mod settings;
pub mod shortcuts;
pub mod status;
pub mod system;
pub mod taskbar;
pub mod tasks;
mod thread;
pub mod update;
pub mod video;
pub mod windows;
pub mod winkey;
