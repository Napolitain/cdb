//! Camera bridge library: a generic PTP core with camera-specific extensions.

pub mod capture;
pub mod config;
pub mod editor;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
pub mod history;
pub mod learn;
#[cfg(feature = "wifi")]
pub mod net;
pub mod ptp;
pub mod safety;
pub mod settings;
pub mod sony;
pub mod usb;
pub mod watch;
