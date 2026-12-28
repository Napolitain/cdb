//! Pixel Shift: one press takes a burst of 4 or 16 photos, with the sensor moved a
//! little between them, to be merged on a computer.
//!
//! The properties are on pages 467 to 470 of Sony's "Camera Control PTP 3 Reference",
//! and page 100 lists them for the ILCE-7RM5. The mode can only be read. Sony's PTP 2
//! reference has controls that switch it and cancel a burst (0xD2D4 and 0xD2D3), but its
//! table on page 27 does not list them for the ILCE-7RM5, so the person uses the menu.

use std::{
    io,
    path::Path,
    time::{Duration, Instant},
};

use super::{
    ARRIVAL_TIME, LOOK_INTERVAL, Saved, WAITING, copy_ready, exposure, failure, patience,
    press_shutter, unsigned,
};
use crate::{
    ptp::{Result, Session, Wire},
    sony::{self, Properties},
};

const MODE: u16 = 0xD239;
const ON: u128 = 1;
const SHOTS: u16 = 0xD23A;
const INTERVAL: u16 = 0xD23B;
/// Longest documented interval, in seconds.
const LONGEST_INTERVAL: u128 = 30;
const SHORTEST_INTERVAL: u128 = 0xFFFF;
const STATUS: u16 = 0xD23C;
const NOT_SHOOTING: u128 = 0;
/// Allowance for each shot besides its exposure and interval. An estimate, not from Sony.
const SHOT_TIME: Duration = Duration::from_millis(2000);

/// Checks that the camera's Pixel Shift mode is on or off, as `wanted`.
///
/// # Errors
/// Fails if it is not, and says what to do.
pub fn expect(properties: &Properties, wanted: bool) -> Result<()> {
    let on = unsigned(properties, MODE) == Some(ON);
    match (on, wanted) {
        (true, false) => Err(failure(
            "Pixel Shift is on, so one press would take a whole burst: use \
             `cdb shoot --pixel-shift`, or switch it off in the camera's menu: \
             Shooting > Drive Mode > Pixel Shift Multi Shoot.",
        )),
        (false, true) => Err(failure(
            "Pixel Shift is off: switch it on and choose 4 or 16 shots in the camera's menu: \
             Shooting > Drive Mode > Pixel Shift Multi Shoot. cdb cannot switch it.",
        )),
        _ => Ok(()),
    }
}

/// What the camera will do on one press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Burst {
    shots: u32,
    interval: Duration,
    exposure: Duration,
}

impl Burst {
    /// Reads the burst the camera is set to, if it can start one now.
    fn read(properties: &Properties) -> Result<Self> {
        expect(properties, true)?;
        if unsigned(properties, STATUS) != Some(NOT_SHOOTING) {
            return Err(failure("the camera is already taking a Pixel Shift burst"));
        }
        let shots = match unsigned(properties, SHOTS) {
            Some(1) => 1,
            Some(4) => 4,
            Some(16) => 16,
            _ => return Err(failure("unknown number of Pixel Shift shots")),
        };
        let interval = match unsigned(properties, INTERVAL) {
            Some(SHORTEST_INTERVAL) => 0,
            Some(seconds @ 0..=LONGEST_INTERVAL) => u64::try_from(seconds).unwrap_or(0),
            _ => return Err(failure("unknown Pixel Shift interval")),
        };
        let exposure = exposure(properties)
            .ok_or_else(|| failure("cannot shoot with an unknown or bulb exposure"))?;
        Ok(Self {
            shots,
            interval: Duration::from_secs(interval),
            exposure,
        })
    }

    /// How long all shots may take, even if the camera sends nothing until the end.
    fn limit(&self) -> Duration {
        (self.interval + self.exposure * 2 + SHOT_TIME) * self.shots + ARRIVAL_TIME
    }

    /// How long the next photo may take after one was copied. Copying takes time too, so
    /// this can go past [`Self::limit`].
    fn gap(&self) -> Duration {
        self.interval + patience(self.exposure)
    }
}

/// Takes one Pixel Shift burst and copies all of it. Presses the shutter button at most
/// once, whatever happens. `stopped` says whether the person wants to give up.
///
/// The RAW files are counted, because they are what gets merged. The camera makes one for
/// each shot; a JPEG or HEIF next to it would be copied without counting.
///
/// # Errors
/// Fails before pressing anything if the mode is off or the camera is busy, and
/// afterwards if the burst is incomplete.
pub fn shoot<W: Wire>(
    session: &mut Session<W>,
    directory: &Path,
    stopped: &impl Fn() -> bool,
    saved: &mut impl FnMut(Saved) -> io::Result<()>,
) -> Result<()> {
    let burst = Burst::read(&sony::properties(session)?)?;
    copy_earlier(session, directory, burst, stopped, saved)?;
    // The person may have used the menu meanwhile.
    let burst = Burst::read(&sony::properties(session)?)?;
    press_shutter(session)?;
    let mut arrived = 0;
    collect(session, directory, burst, stopped, &mut |photo| {
        arrived += u32::from(is_raw(&photo.path));
        saved(photo)?;
        Ok(arrived)
    })
    .and_then(|()| {
        (arrived == burst.shots)
            .then_some(())
            .ok_or_else(|| failure("these are not the photos of one burst"))
    })
    .map_err(|error| {
        failure(&format!(
            "Pixel Shift burst failed with {arrived} of {} RAW files copied: {error}\n\
             The shutter button was pressed once, and is not pressed again.",
            burst.shots
        ))
    })
}

/// Copies every photo taken before, also those still being prepared, so that none is
/// mistaken for a part of the burst.
fn copy_earlier<W: Wire>(
    session: &mut Session<W>,
    directory: &Path,
    burst: Burst,
    stopped: &impl Fn() -> bool,
    saved: &mut impl FnMut(Saved) -> io::Result<()>,
) -> Result<()> {
    let start = Instant::now();
    while copy_ready(session, directory, saved)? {
        if stopped() || start.elapsed() >= session.scale(patience(burst.exposure)) {
            return Err(failure(
                "the camera is still preparing earlier photos, so nothing was pressed",
            ));
        }
        session.pause(LOOK_INTERVAL);
    }
    if stopped() {
        return Err(failure("stopped before pressing anything"));
    }
    Ok(())
}

/// Copies photos until the burst is over. `saved` returns the number of RAW files so far.
fn collect<W: Wire>(
    session: &mut Session<W>,
    directory: &Path,
    burst: Burst,
    stopped: &impl Fn() -> bool,
    saved: &mut impl FnMut(Saved) -> io::Result<u32>,
) -> Result<()> {
    let mut deadline = Instant::now() + session.scale(burst.limit());
    let gap = session.scale(burst.gap());
    let mut arrived = 0;
    loop {
        copy_ready(session, directory, &mut |photo| {
            arrived = saved(photo)?;
            deadline = deadline.max(Instant::now() + gap);
            Ok(())
        })?;
        let properties = sony::properties(session)?;
        let shooting = unsigned(&properties, STATUS) != Some(NOT_SHOOTING);
        let waiting = unsigned(&properties, WAITING).is_some_and(|waiting| waiting > 0);
        if arrived >= burst.shots && !shooting && !waiting {
            return Ok(());
        }
        if stopped() {
            return Err(failure("stopped; the camera may still be shooting"));
        }
        if Instant::now() >= deadline {
            return Err(failure(if shooting {
                "the camera still reports that it is shooting, but sends nothing more"
            } else {
                "the camera sends nothing more"
            }));
        }
        session.pause(LOOK_INTERVAL);
    }
}

fn is_raw(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("arw"))
}

#[cfg(test)]
mod tests;
