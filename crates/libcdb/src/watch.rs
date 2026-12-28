//! Detecting what changed on the camera.

use crate::{
    ptp::Value,
    sony::{Access, Properties},
};

/// A property whose value or access changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// Property code.
    pub code: u16,
    /// Earlier value.
    pub from: Value,
    /// Current value.
    pub to: Value,
    /// Earlier access.
    pub access_before: Access,
    /// Current access.
    pub access: Access,
}

/// Lists the properties whose value or access differs, ordered by code.
/// Properties present on only one side are ignored.
#[must_use]
pub fn compare(before: &Properties, after: &Properties) -> Vec<Event> {
    after
        .entries
        .iter()
        .filter_map(|new| {
            let old = before.get(new.code)?;
            let changed = old.current != new.current || old.access() != new.access();
            changed.then(|| Event {
                code: new.code,
                from: old.current.clone(),
                to: new.current.clone(),
                access_before: old.access(),
                access: new.access(),
            })
        })
        .collect()
}
