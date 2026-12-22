//! Settings that hold only while something else is done.

use super::{Change, Outcome, PRIORITY, SETTINGS, apply_all, plan, take_control, write_raw};
use crate::{
    ptp::{Error, Result, Session, Wire},
    sony::{self, Access, Properties},
};

/// The camera's dial decides this one again as soon as the computer lets go.
const MODE: &str = "mode";

/// Changes settings, runs `action`, and puts everything back even if either failed.
///
/// The computer keeps control throughout, so the mode can differ from the dial's.
///
/// # Errors
/// Fails if a setting cannot be changed or put back, or if `action` fails.
pub fn during<W: Wire, T>(
    session: &mut Session<W>,
    wanted: &[(String, String)],
    action: impl FnOnce(&mut Session<W>) -> Result<T>,
) -> Result<T> {
    let original = sony::properties(session)?;
    plan(&original, wanted).map_err(Error::Protocol)?;
    let previous = take_control(session)?;
    let mut applied = Vec::new();
    let result = change(session, wanted, &mut applied).and_then(|()| action(session));
    let restored = restore(session, &original, &applied, previous);
    match (result, restored) {
        (result, Ok(())) => result,
        (Ok(_), Err(problem)) => Err(problem),
        (Err(error), Err(problem)) => Err(Error::Protocol(format!("{error}; also, {problem}"))),
    }
}

/// Changes the mode first, because it decides what else can be changed.
fn change<W: Wire>(
    session: &mut Session<W>,
    wanted: &[(String, String)],
    applied: &mut Vec<Change>,
) -> Result<()> {
    for is_mode in [true, false] {
        let group: Vec<_> = wanted
            .iter()
            .filter(|(name, _)| (name == MODE) == is_mode)
            .cloned()
            .collect();
        let changes = plan(&sony::properties(session)?, &group).map_err(Error::Protocol)?;
        let mut outcome = Outcome::default();
        let result = apply_all(session, &changes, &mut outcome);
        applied.append(&mut outcome.applied);
        result?;
        report("cannot set", &outcome)?;
    }
    Ok(())
}

fn report(what: &str, outcome: &Outcome) -> Result<()> {
    if outcome.failed.is_empty() {
        return Ok(());
    }
    let list: Vec<_> = outcome
        .failed
        .iter()
        .map(|failed| {
            let Change { name, to, .. } = &failed.change;
            format!("{name}={to} ({})", failed.reason)
        })
        .collect();
    Err(Error::Protocol(format!("{what} {}", list.join(", "))))
}

fn restore<W: Wire>(
    session: &mut Session<W>,
    original: &Properties,
    applied: &[Change],
    previous: Option<u8>,
) -> Result<()> {
    // The camera remembers some settings for each mode, so undo them in the mode
    // they were made in, then the mode.
    let (mode, others): (Vec<_>, Vec<_>) = applied
        .iter()
        .map(|change| Change {
            name: change.name.clone(),
            from: change.to.clone(),
            to: change.from.clone(),
        })
        .partition(|change| change.name == MODE);
    let undone = [others, mode]
        .iter()
        .try_for_each(|changes| apply_all(session, changes, &mut Outcome::default()));
    let released = previous.map_or(Ok(()), |value| write_raw(session, PRIORITY, &[value]));
    undone
        .and(released)
        .and_then(|()| settle(session, original))
        .map_err(|error| Error::Protocol(format!("some settings may not be back: {error}")))
}

/// Compares everything that could be changed before, and corrects what differs.
fn settle<W: Wire>(session: &mut Session<W>, original: &Properties) -> Result<()> {
    let wanted: Vec<_> = SETTINGS
        .iter()
        .filter_map(|setting| {
            let property = original.get(setting.code)?;
            (property.access() == Access::Writable)
                .then(|| (setting.name.to_owned(), setting.format(&property.current)))
        })
        .collect();
    let changes = plan(&sony::properties(session)?, &wanted).map_err(Error::Protocol)?;
    let mut outcome = Outcome::default();
    super::apply(session, &changes, &mut outcome)?;
    report("could not restore", &outcome)
}
