use super::{Kind, Outcome, SETTINGS, Setting, apply, during, find, plan};
use crate::{
    fake::FakeCamera,
    ptp::{Result, Session, Value},
    safety::WritableProperty,
    sony,
};

fn wanted(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

fn change(camera: &mut FakeCamera, pairs: &[(&str, &str)]) -> (Outcome, Result<()>) {
    let mut outcome = Outcome::default();
    let result = Session::open(camera).and_then(|mut session| {
        let properties = sony::properties(&mut session)?;
        let changes = plan(&properties, &wanted(pairs)).unwrap_or_else(|error| panic!("{error}"));
        apply(&mut session, &changes, &mut outcome)
    });
    (outcome, result)
}

fn reasons(outcome: &Outcome) -> Vec<(&str, &str)> {
    outcome
        .failed
        .iter()
        .map(|failed| (failed.change.name.as_str(), failed.reason.as_str()))
        .collect()
}

#[test]
fn every_setting_may_be_written_and_has_a_unique_name() {
    for setting in SETTINGS {
        assert!(
            WritableProperty::try_from(setting.code).is_ok(),
            "{setting:?}"
        );
        assert_eq!(
            find(setting.name).map(|found| found.code),
            Some(setting.code)
        );
    }
}

#[test]
fn values_read_as_on_the_camera() {
    let cases = [
        ("aperture", 280, "2.8"),
        ("aperture", 1100, "11"),
        ("shutter-speed", 0x0001_00FA, "1/250"),
        ("shutter-speed", 0x003C_000A, "6s"),
        ("shutter-speed", 0x0004_000A, "0.4s"),
        ("shutter-speed", 0x0001_000A, "1/10"),
        ("shutter-speed", 0x0001_0001, "1s"),
        ("shutter-speed", 0x0002_0003, "2/3"),
        ("shutter-speed", 0, "bulb"),
        ("shutter-speed", 5, "#5"),
        ("shutter-speed", 0x0005_0000, "#327680"),
        ("aperture", 0, "#0"),
        ("iso", 0x00FF_FFFF, "auto"),
        ("iso", 0x1000_0032, "50"),
        ("iso", 32000, "32000"),
        ("iso", 0x0100_0064, "#16777316"),
        ("white-balance", 0x8012, "color-temperature"),
        ("drive", 0x0004_8337, "bracket-continuous-0.3ev-3"),
        ("drive", 0x0005_8510, "bracket-single-1ev-5"),
        ("drive", 0x0005_8340, "bracket-single-1.3ev-3"),
        ("drive", 0x0004_C237, "bracket-continuous-0.3ev-2-plus"),
        ("drive", 0x0005_C23E, "bracket-single-0.3ev-2-minus"),
        ("drive", 0x0003_8005, "self-timer-2s"),
        ("drive", 0x0004_8037, "#294967"),
        ("color-temperature", 5600, "5600"),
        ("file-format", 5, "heif"),
        ("file-format", 9, "#9"),
        ("long-exposure-nr", 1, "off"),
        ("long-exposure-nr", 2, "on"),
        ("interval-time", 30, "3"),
        ("interval-time", 15, "1.5"),
        ("focus-bracket-interval", 0xFFFF, "shortest"),
        ("focus-bracket-interval", 50, "5"),
        ("profile-knee-point", 9750, "97.5"),
        ("white-balance-amber-blue", 192, "0"),
        ("white-balance-amber-blue", 228, "a9"),
        ("white-balance-green-magenta", 187, "m1.25"),
        ("slot-recording", 0x101, "both"),
        ("dro", 0x1F, "auto"),
        ("high-iso-nr", 1, "off"),
        ("high-iso-nr", 2, "low"),
        ("high-iso-nr", 3, "normal"),
    ];
    for (name, raw, expected) in cases {
        let label = find(name).map(|setting| setting.format(&Value::Unsigned(raw)));
        assert_eq!(label.as_deref(), Some(expected), "{name} {raw}");
    }
    let compensation = |raw| Kind::Exposure.describe(raw);
    assert_eq!(compensation(300).as_deref(), Some("+0.3"));
    assert_eq!(compensation(-1700).as_deref(), Some("-1.7"));
    assert_eq!(compensation(0).as_deref(), Some("0"));
}

#[test]
fn every_value_of_the_real_camera_can_be_written_back() {
    let mut camera = FakeCamera::a7r5();
    let mut checked = 0;
    for setting in SETTINGS {
        let property = camera.property(setting.code).clone();
        let crate::sony::Choices::List { settable, .. } = &property.choices else {
            continue;
        };
        for value in settable {
            let text = setting.format(value);
            assert!(
                !text.starts_with('#'),
                "{} lacks a label: {text}",
                setting.name
            );
            assert_eq!(
                setting.parse(&text, &property).as_ref(),
                Ok(value),
                "{text}"
            );
            assert!(value.encode(property.datatype).is_some(), "{text}");
            checked += 1;
        }
    }
    assert!(checked > 300, "only {checked} values checked");
}

#[test]
fn common_spellings_are_accepted() {
    let same = |name: &str, text: &str, label: &str| {
        find(name).is_some_and(|setting: &Setting| setting.same(text, label))
    };
    assert!(same("aperture", "f/2.8", "2.8"));
    assert!(same("aperture", "4.0", "4"));
    assert!(same("shutter-speed", "6", "6s"));
    assert!(same("iso", "ISO 800", "800"));
    assert!(same("exposure-compensation", "0.3", "+0.3"));
    assert!(same("exposure-compensation", "+1.0 EV", "+1"));
    assert!(same("color-temperature", "5600K", "5600"));
    assert!(same("focus-area", "Flexible Spot M", "flexible-spot-m"));
    assert!(!same("exposure-compensation", "-0.3", "+0.3"));
    assert!(!same("iso", "80", "800"));
}

#[test]
fn changes_are_applied_and_control_returned_to_the_camera() {
    let mut camera = FakeCamera::a7r5();
    let (outcome, result) = change(&mut camera, &[("aperture", "f/4"), ("iso", "800")]);
    assert!(result.is_ok());
    assert_eq!(outcome.applied.len(), 2);
    assert!(outcome.failed.is_empty());
    let codes: Vec<u16> = camera.writes.iter().map(|(code, _)| *code).collect();
    assert_eq!(codes, [0xD25A, 0x5007, 0xD21E, 0xD25A]);
    assert_eq!(camera.property(0xD25A).current, Value::Unsigned(0));
    assert_eq!(camera.property(0x5007).current, Value::Unsigned(400));
}

#[test]
fn plan_skips_equal_values_and_rejects_unknown_names() {
    let mut camera = FakeCamera::a7r5();
    let properties =
        Session::open(&mut camera).and_then(|mut session| sony::properties(&mut session));
    let Ok(properties) = properties else {
        panic!("fake camera failed")
    };
    assert_eq!(
        plan(
            &properties,
            &wanted(&[("aperture", "2.80"), ("iso", "Auto")])
        ),
        Ok(Vec::new())
    );
    let last = plan(&properties, &wanted(&[("iso", "100"), ("iso", "200")]));
    assert!(last.is_ok_and(|changes| changes.len() == 1 && changes[0].to == "200"));
    assert!(plan(&properties, &wanted(&[("isoo", "100")])).is_err());
}

#[test]
fn a_setting_unlocked_by_another_is_retried() {
    let mut camera = FakeCamera::a7r5();
    // Drive unlocks aperture, which comes later, and silent mode, which comes earlier.
    camera.property(0xD0DB).enabled_flag = 0;
    camera.rules.push(|camera, code| {
        if code == 0x5013 {
            camera.property(0xD0DB).enabled_flag = 1;
        }
    });
    let (outcome, _) = change(
        &mut camera,
        &[("silent", "on"), ("drive", "continuous-low")],
    );
    let applied: Vec<_> = outcome.applied.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(applied, ["drive", "silent"]);
}

#[test]
fn color_temperature_follows_white_balance() {
    let mut camera = FakeCamera::a7r5();
    camera.rules.push(|camera, code| {
        if code == 0x5005 {
            camera.property(0xD20F).enabled_flag = 1;
        }
    });
    let pairs = [
        ("color-temperature", "5600"),
        ("white-balance", "color-temperature"),
    ];
    let (outcome, _) = change(&mut camera, &pairs);
    assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
    assert_eq!(camera.property(0xD20F).current, Value::Unsigned(5600));
    let property = camera.property(0xD20F);
    if let crate::sony::Choices::Range { min, .. } = &mut property.choices {
        *min = Value::Unsigned(2530);
    }
    let (outcome, _) = change(&mut camera, &[("color-temperature", "5630")]);
    assert!(outcome.failed.is_empty(), "steps count from the minimum");
    let (outcome, _) = change(&mut camera, &[("color-temperature", "5700")]);
    assert_eq!(
        reasons(&outcome),
        [("color-temperature", "must be 2530 to 9900 in steps of 100")]
    );
}

#[test]
fn failures_are_explained_and_do_not_stop_other_changes() {
    let mut camera = FakeCamera::a7r5();
    camera.ignore = Some(0x5007);
    let pairs = [
        ("aperture", "4"),
        ("shutter-speed", "1/250"),
        ("focus-mode", "telepathy"),
        ("iso", "800"),
    ];
    let (outcome, result) = change(&mut camera, &pairs);
    assert!(result.is_ok());
    assert_eq!(outcome.applied.len(), 1);
    assert_eq!(
        reasons(&outcome),
        [
            (
                "aperture",
                "the camera accepted the change but did not make it"
            ),
            (
                "focus-mode",
                "\"telepathy\" is not available now; see `cdb explain focus-mode`"
            ),
            (
                "shutter-speed",
                "locked by the camera's current mode or another setting"
            ),
        ]
    );
}

#[test]
fn a_change_reverted_by_another_is_reported() {
    let mut camera = FakeCamera::a7r5();
    camera.rules.push(|camera, code| {
        if code == 0xD21E {
            camera.property(0x5007).current = Value::Unsigned(280);
        }
    });
    let (outcome, _) = change(&mut camera, &[("aperture", "4"), ("iso", "800")]);
    assert_eq!(
        reasons(&outcome),
        [("aperture", "changed back by another setting")]
    );
}

#[test]
fn refusal_and_lost_connection_keep_the_outcome_accurate() {
    let mut camera = FakeCamera::a7r5();
    camera.property(0xD25A).current = Value::Unsigned(1);
    camera.refuse = Some((0x9205, 0x2019));
    let (outcome, result) = change(&mut camera, &[("iso", "800")]);
    assert!(result.is_ok());
    assert!(outcome.failed[0].reason.contains("0x2019"));

    let mut camera = FakeCamera::a7r5();
    camera.disconnect_after = Some(3);
    let (outcome, result) = change(&mut camera, &[("aperture", "4"), ("iso", "800")]);
    assert!(result.is_err());
    assert_eq!(outcome.applied.len(), 1);
}

#[test]
fn ranges_accept_their_own_units_and_signs() {
    let mut camera = FakeCamera::a7r5();
    let pairs = [
        ("look-contrast", "-3"),
        ("look-shadows", "+2"),
        ("interval-time", "12s"),
        ("white-balance-green-magenta", "G1.25"),
        ("monitor-brightness", "-3"),
        ("interval-shots", "0"),
        ("interval-start", "0"),
        ("white-balance-amber-blue", "a0.25"),
    ];
    let (outcome, result) = change(&mut camera, &pairs);
    assert!(result.is_ok());
    assert_eq!(
        find("interval-time").map(|setting| setting.choices(camera.property(0xD16B))),
        Some(vec!["1 to 60 in steps of 1".to_owned()])
    );
    assert_eq!(camera.property(0xD0FB).current, Value::Signed(-3));
    assert_eq!(camera.property(0xD0FD).current, Value::Signed(2));
    assert_eq!(camera.property(0xD16B).current, Value::Unsigned(120));
    assert_eq!(camera.property(0xD210).current, Value::Unsigned(197));
    assert_eq!(
        reasons(&outcome),
        [
            ("interval-start", "must be 1 to 5999 in steps of 1"),
            ("interval-shots", "must be 1 to 9999 in steps of 1"),
            (
                "white-balance-amber-blue",
                "must be b7 to a7 in steps of 0.5"
            ),
            ("monitor-brightness", "must be -2 to 2 in steps of 1"),
        ]
    );
}

/// Lets the computer choose the mode only while it has control, as an A7R V does.
fn dial_decides_the_mode(camera: &mut FakeCamera) {
    camera.property(0x500E).current = Value::Unsigned(0x0002_0003);
    camera.rules.push(|camera, code| {
        for locked in [0x500E, 0xD20D] {
            let choices = &mut camera.property(locked).choices;
            if let crate::sony::Choices::List { settable, reported } = choices {
                settable.clone_from(reported);
            }
        }
        let computer = camera.property(0xD25A).current == Value::Unsigned(1);
        let mode = camera.property(0x500E);
        mode.enabled_flag = if computer { 1 } else { 2 };
        if !computer {
            mode.current = Value::Unsigned(0x0002_0003);
        }
        let manual = mode.current == Value::Unsigned(1);
        camera.property(0xD20D).enabled_flag = if manual { 1 } else { 2 };
        if code == 0x500E {
            camera.property(0x5007).current = Value::Unsigned(if manual { 1100 } else { 280 });
        }
    });
}

const MANUAL: [(&str, &str); 3] = [
    ("shutter-speed", "1/125"),
    ("mode", "manual"),
    ("iso", "100"),
];

#[test]
fn temporary_settings_hold_during_the_action_and_are_put_back() {
    for succeed in [true, false] {
        let mut camera = FakeCamera::a7r5();
        dial_decides_the_mode(&mut camera);
        let before: Vec<_> = [0x500E, 0x5007, 0xD21E, 0xD25A, 0xD20D]
            .map(|code| camera.property(code).current.clone())
            .into();
        let result = Session::open(&mut camera).and_then(|mut session| {
            during(&mut session, &wanted(&MANUAL), |session| {
                let now = sony::properties(session)?;
                let raw = |code| now.get(code).map(|property| property.current.clone());
                assert_eq!(raw(0x500E), Some(Value::Unsigned(1)));
                assert_eq!(raw(0xD20D), Some(Value::Unsigned(0x0001_007D)));
                assert_eq!(raw(0xD21E), Some(Value::Unsigned(100)));
                if succeed {
                    Ok(())
                } else {
                    Err(crate::ptp::Error::Protocol("no photo".into()))
                }
            })
        });
        assert_eq!(result.is_ok(), succeed, "{result:?}");
        let after: Vec<_> = [0x500E, 0x5007, 0xD21E, 0xD25A, 0xD20D]
            .map(|code| camera.property(code).current.clone())
            .into();
        assert_eq!(after, before);
    }
}

#[test]
fn nothing_is_done_if_a_temporary_setting_fails() {
    let mut camera = FakeCamera::a7r5();
    dial_decides_the_mode(&mut camera);
    let iso = camera.property(0xD21E).current.clone();
    let result = Session::open(&mut camera).and_then(|mut session| {
        let pairs = [("mode", "manual"), ("iso", "100"), ("shutter-speed", "1/3")];
        let pairs = [&pairs[..], &[("aperture", "1.1")]].concat();
        during(&mut session, &wanted(&pairs), |_| -> Result<()> {
            panic!("must not run");
        })
    });
    let error = result.err().map(|error| error.to_string());
    assert!(error.is_some_and(|error| error.contains("cannot set aperture=1.1")));
    assert_eq!(camera.property(0xD21E).current, iso);
    assert_eq!(
        camera.property(0x500E).current,
        Value::Unsigned(0x0002_0003)
    );
}

#[test]
fn a_setting_that_cannot_be_put_back_is_reported() {
    let mut camera = FakeCamera::a7r5();
    let result = Session::open(&mut camera)
        .and_then(|mut session| during(&mut session, &wanted(&[("iso", "100")]), |_| Ok(())));
    assert!(result.is_ok(), "{result:?}");
    camera.rules.push(|camera, code| {
        if code == 0xD21E {
            camera.property(0xD21E).current = Value::Unsigned(100);
        }
    });
    let result = Session::open(&mut camera)
        .and_then(|mut session| during(&mut session, &wanted(&[("iso", "100")]), |_| Ok(())));
    let error = result.err().map(|error| error.to_string());
    assert!(error.is_some_and(|error| error.contains("some settings may not be back")));
}

#[test]
fn a_dropped_change_is_sent_again() {
    let mut camera = FakeCamera::a7r5();
    camera.rules.push(|camera, code| {
        let sent = camera.writes.iter().filter(|(c, _)| *c == code).count();
        if code == 0xD21E && sent == 1 {
            camera.property(code).current = Value::Unsigned(640);
        }
    });
    let (outcome, _) = change(&mut camera, &[("iso", "800")]);
    assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
    assert_eq!(camera.property(0xD21E).current, Value::Unsigned(800));
}

#[test]
fn a_setting_that_unlocks_late_is_waited_for() {
    let mut camera = FakeCamera::a7r5();
    camera.property(0xD21E).enabled_flag = 2;
    // The camera unlocks it by itself, some property listings later.
    camera.unlock = Some((0xD21E, 8));
    let (outcome, _) = change(&mut camera, &[("iso", "800")]);
    assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
}

#[test]
fn a_value_that_sony_forbids_is_not_sent() -> Result<()> {
    let mut camera = FakeCamera::a7r5();
    let shots = WritableProperty::try_from(0xD23A).map_err(std::io::Error::other)?;
    let mut session = Session::open(&mut camera)?;
    assert!(session.set_property(shots, &[16, 0]).is_err());
    session.close()?;
    assert!(!camera.requests.contains(&0x9205));
    Ok(())
}
