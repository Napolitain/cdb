//! Camera bridge library: a generic PTP core with camera-specific extensions.

pub mod capture;
pub mod cli;
pub mod config;
pub mod editor;
#[cfg(test)]
mod fake;
pub mod history;
pub mod learn;
pub mod ptp;
pub mod safety;
pub mod settings;
pub mod sony;
pub mod usb;
pub mod watch;
