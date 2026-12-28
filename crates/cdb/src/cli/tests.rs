use std::{fs, io, path::Path};

use clap::Parser;
use serde_json::Value as Json;

use super::{Cli, devices, query, select};
use libcdb::{
    fake::FakeCamera,
    ptp::{Result, Value},
    sony::{Choices, Property},
    usb::Listing,
};

/// ISO with two lists, a locked range, and an unnamed text property.
fn camera() -> FakeCamera {
    let property = |code, datatype, flags: [u8; 2], current: Value, choices| Property {
        code,
        datatype,
        access_flag: flags[0],
        enabled_flag: flags[1],
        default: current.clone(),
        current,
        choices,
    };
    let unsigned = |values: &[u128]| values.iter().copied().map(Value::Unsigned).collect();
    FakeCamera::new(vec![
        property(
            0xD21E,
            6,
            [1, 1],
            Value::Unsigned(100),
            Choices::List {
                settable: unsigned(&[100, 200]),
                reported: unsigned(&[400]),
            },
        ),
        property(
            0xD05A,
            3,
            [1, 0],
            Value::Signed(-2),
            Choices::Range {
                min: Value::Signed(-10),
                max: Value::Signed(10),
                step: Value::Signed(1),
            },
        ),
        property(
            0xD002,
            0xFFFF,
            [0, 1],
            Value::Text("hé".to_owned()),
            Choices::Unspecified,
        ),
    ])
}

fn run_in(home: &Path, camera: &mut FakeCamera, arguments: &[&str]) -> (String, Result<()>) {
    let cli = Cli::parse_from([&["cdb"], arguments].concat());
    let mut out = Vec::new();
    let result = query(camera, &cli, home, &mut io::empty(), &mut out);
    (String::from_utf8_lossy(&out).into_owned(), result)
}

/// Runs a command that must not touch the home directory.
fn run(camera: &mut FakeCamera, arguments: &[&str]) -> (String, Result<()>) {
    run_in(Path::new("/nonexistent"), camera, arguments)
}

/// Runs a command that needs no camera.
fn run_offline(home: &Path, arguments: &[&str]) -> (String, Result<()>) {
    let cli = Cli::parse_from([&["cdb"], arguments].concat());
    let mut out = Vec::new();
    let result = super::run(&cli, home, &mut io::empty(), &mut out);
    (String::from_utf8_lossy(&out).into_owned(), result)
}

fn error(result: Result<()>) -> String {
    result
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default()
}

#[test]
fn info_reports_the_camera_and_closes_the_session() {
    let mut camera = camera();
    let (output, result) = run(&mut camera, &["info"]);
    assert!(result.is_ok());
    assert!(output.contains("Sony ILCE-7RM5"));
    assert!(output.contains("Sony PTP 3.00"));
    assert_eq!(
        camera.requests,
        [0x1002, 0x1001, 0x9201, 0x9201, 0x9202, 0x9201, 0x1003]
    );
}

#[test]
fn info_json_lists_codes() {
    let (output, _) = run(&mut camera(), &["info", "--json"]);
    let json: Json = serde_json::from_str(&output).unwrap_or_default();
    assert_eq!(json["model"], "ILCE-7RM5");
    assert_eq!(json["sony_properties"][0], "0xd21e");
    assert_eq!(json["sony_controls"][0], "0xd2c1");
}

#[test]
fn props_json_keeps_values_access_and_choices() {
    let (output, result) = run(&mut camera(), &["props", "--json"]);
    assert!(result.is_ok());
    let json: Json = serde_json::from_str(&output).unwrap_or_default();
    let access: Vec<_> = (0..3).map(|index| &json[index]["access"]).collect();
    assert_eq!(access, ["ro", "locked", "rw"]);
    assert_eq!(json[1]["current"], -2);
    assert_eq!(json[1]["choices"]["min"], -10);
    assert_eq!(json[0]["current"], "hé");
    assert_eq!(
        json[2]["choices"]["settable"],
        serde_json::json!([100, 200])
    );
    assert_eq!(json[2]["choices"]["reported"], serde_json::json!([400]));
}

#[test]
fn props_can_be_filtered() {
    let (output, _) = run(&mut camera(), &["props", "D21E"]);
    assert!(output.contains("0xd21e  rw"));
    assert!(output.contains("(2 choices)"));
    assert!(!output.contains("0xd05a"));
    let (output, _) = run(&mut camera(), &["props", "--unknown"]);
    assert!(!output.contains("0xd21e"));
    assert!(output.contains("0xd05a  locked"));
    assert!(output.contains("(-10..10 step 1)"));
}

#[test]
fn truncated_properties_are_shown_and_reported() {
    let mut camera = camera();
    camera.truncate = 10;
    let (output, result) = run(&mut camera, &["props"]);
    assert!(output.contains("0xd21e"));
    let message = result.err().map(|error| error.to_string());
    assert!(message.is_some_and(|message| message.contains("property 3 of 3")));
    assert_eq!(camera.requests.last(), Some(&0x1003));
}

#[test]
fn refusal_names_the_operation_and_still_closes() {
    let mut camera = camera();
    camera.refuse = Some((0x9209, 0x2019));
    let (_, result) = run(&mut camera, &["props"]);
    assert_eq!(
        result.err().map(|error| error.to_string()).as_deref(),
        Some("camera refused Sony SDIO_GetAllExtDevicePropInfo (response 0x2019)")
    );
    assert_eq!(camera.requests.last(), Some(&0x1003));
}

fn listing(id: &str, vendor: u16) -> Listing {
    Listing {
        id: id.to_owned(),
        vendor,
        product: 0x0E0C,
        name: "ILCE-TEST".to_owned(),
    }
}

#[test]
fn devices_are_listed_as_text_and_json() {
    let cameras = [listing("1:2", 0x054C)];
    let mut text = Vec::new();
    assert!(devices(&cameras, false, &mut text).is_ok());
    assert_eq!(text, b"1:2\t054c:0e0c\tILCE-TEST\n");
    let mut json = Vec::new();
    assert!(devices(&cameras, true, &mut json).is_ok());
    let json: Json = serde_json::from_slice(&json).unwrap_or_default();
    assert_eq!(json[0]["usb"], "054c:0e0c");
}

#[test]
fn camera_is_selected_or_the_reason_explained() {
    let sony = listing("1:2", 0x054C);
    let other = listing("1:3", 0x04A9);
    let both = [sony.clone(), other];
    let idle = [(0x054C, 0x096F)];
    assert_eq!(select(&[sony], None, &idle).ok(), Some(0));
    assert_eq!(select(&both, Some("1:2"), &[]).ok(), Some(0));

    let explains = |cameras: &[Listing], id, idle: &[_], expected: &str| {
        let message = select(cameras, id, idle)
            .err()
            .map(|error| error.to_string());
        assert!(
            message.is_some_and(|message| message.contains(expected)),
            "{expected}"
        );
    };
    explains(&[], None, &[], "no camera found");
    explains(
        &[],
        None,
        &idle,
        "(054c:096f) is connected, but not in remote",
    );
    explains(&both, None, &[], "several cameras");
    explains(&both, Some("9:9"), &[], "no camera with ID 9:9");
    explains(&both, Some("1:3"), &[], "only Sony");
}

#[test]
fn settings_are_read_and_explained() {
    let mut camera = FakeCamera::a7r5();
    assert_eq!(run(&mut camera, &["get", "aperture"]).0, "2.8\n");
    let (output, _) = run(&mut camera, &["get"]);
    assert!(output.contains("iso                          auto\n"));
    assert!(output.contains("shutter-speed                6s  (locked)\n"));
    let (output, _) = run(&mut camera, &["get", "iso", "mode", "--json"]);
    let json: Json = serde_json::from_str(&output).unwrap_or_default();
    assert_eq!(json["mode"]["value"], "aperture-priority");
    assert_eq!(json["iso"]["access"], "rw");

    let (output, _) = run(&mut camera, &["explain", "shutter-speed"]);
    assert!(output.contains("cannot be changed now"));
    assert!(output.contains("  1/250\n"));
    let (output, _) = run(&mut camera, &["explain", "color-temperature", "--json"]);
    assert!(output.contains("2500 to 9900 in steps of 100"));
    assert!(error(run(&mut camera, &["get", "nope"]).1).contains("unknown setting"));
    assert!(camera.writes.is_empty());
}

#[test]
fn dry_run_writes_nothing() -> std::io::Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    let (output, result) = run_in(home.path(), &mut camera, &["set", "iso=800", "--dry-run"]);
    assert!(result.is_ok());
    assert_eq!(output, "iso: auto -> 800\n");
    assert!(camera.writes.is_empty());
    assert_eq!(fs::read_dir(home.path())?.count(), 0);
    Ok(())
}

#[test]
fn dry_run_says_what_is_locked() -> std::io::Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    let set = ["set", "iso=800", "pixel-shift-shots=4", "--dry-run"];
    let (output, result) = run_in(home.path(), &mut camera, &set);
    assert!(result.is_ok());
    assert!(output.contains("iso: auto -> 800\n"));
    assert!(output.contains("pixel-shift-shots: 0 -> 4  (locked now"));
    let (output, _) = run_in(home.path(), &mut camera, &[&set[..], &["--json"]].concat());
    let json: Json = serde_json::from_str(&output)?;
    assert_eq!(json["locked"], serde_json::json!(["pixel-shift-shots"]));
    assert!(camera.writes.is_empty());
    Ok(())
}

#[test]
fn sixteen_pixel_shift_shots_are_left_to_the_menu() -> std::io::Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    camera.pixel_shift_on(1);
    camera.property(0xD23A).choices = Choices::List {
        settable: [1, 4, 16].map(Value::Unsigned).to_vec(),
        reported: Vec::new(),
    };
    let (output, result) = run_in(home.path(), &mut camera, &["set", "pixel-shift-shots=16"]);
    assert!(result.is_err());
    assert!(output.contains("only in the camera's own menu"), "{output}");
    assert_eq!(camera.property(0xD23A).current, Value::Unsigned(1));
    let (_, result) = run_in(home.path(), &mut camera, &["set", "pixel-shift-shots=4"]);
    assert!(result.is_ok());
    assert_eq!(camera.property(0xD23A).current, Value::Unsigned(4));
    Ok(())
}

#[test]
fn changes_can_be_undone_one_command_at_a_time() -> std::io::Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    let before = camera.properties.clone();
    for arguments in [
        ["set", "iso=800", "aperture=4"],
        ["set", "iso=1600", "drive=continuous-low"],
    ] {
        assert!(run_in(home.path(), &mut camera, &arguments).1.is_ok());
    }
    let (history, _) = run_offline(home.path(), &["history"]);
    assert!(history.starts_with("1 back:\n  drive: single -> continuous-low\n  iso: 800 -> 1600"));
    assert!(
        run_offline(home.path(), &["history", "--json"])
            .0
            .contains("TEST-SERIAL")
    );

    let (output, _) = run_in(home.path(), &mut camera, &["undo"]);
    assert!(output.contains("iso: 1600 -> 800"));
    assert!(run_in(home.path(), &mut camera, &["undo"]).1.is_ok());
    assert_eq!(camera.properties, before);
    let (_, result) = run_in(home.path(), &mut camera, &["undo"]);
    assert!(error(result).contains("nothing to undo"));
    Ok(())
}

#[test]
fn failed_undo_is_kept_for_later() -> std::io::Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    assert!(
        run_in(home.path(), &mut camera, &["set", "iso=800", "aperture=4"])
            .1
            .is_ok()
    );
    camera.property(0x5007).enabled_flag = 0;
    let (output, result) = run_in(home.path(), &mut camera, &["undo"]);
    assert!(output.contains("aperture: 4 -> 2.8 FAILED: locked"));
    assert!(error(result).contains("1 settings were not changed"));
    let (history, _) = run_offline(home.path(), &["history"]);
    assert_eq!(history, "1 back:\n  aperture: 2.8 -> 4\n");
    Ok(())
}

#[test]
fn changes_before_a_lost_connection_are_recorded() -> std::io::Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    camera.disconnect_after = Some(3);
    let (_, result) = run_in(home.path(), &mut camera, &["set", "iso=800", "aperture=4"]);
    assert!(result.is_err());
    let (history, _) = run_offline(home.path(), &["history"]);
    assert_eq!(history, "1 back:\n  aperture: 2.8 -> 4\n");
    Ok(())
}

#[test]
fn configuration_round_trips_through_a_file() -> std::io::Result<()> {
    let home = tempfile::tempdir()?;
    let file = home.path().join("camera.toml");
    let name = file.to_string_lossy().into_owned();
    let mut camera = FakeCamera::a7r5();
    camera.property(0x500E).enabled_flag = 1;
    let run = |camera: &mut FakeCamera, arguments: &[&str]| run_in(home.path(), camera, arguments);

    assert!(run(&mut camera, &["config", "save", &name]).1.is_ok());
    let saved = fs::read_to_string(&file)?;
    assert!(saved.starts_with("camera = \"ILCE-7RM5\"\n\n[settings]\n"));
    assert!(saved.contains("iso = \"auto\"\n"));
    assert!(
        !saved.contains("shutter-speed"),
        "locked values are not saved"
    );
    assert_eq!(
        run(&mut camera, &["config", "diff", &name]).0,
        "nothing to change\n"
    );

    assert!(!saved.contains("\nmode"), "the dial decides the mode");
    assert!(!saved.contains("live-view-quality"));

    fs::write(&file, saved.replace("iso = \"auto\"", "iso = 800"))?;
    assert_eq!(
        run(&mut camera, &["config", "diff", &name]).0,
        "iso: auto -> 800\n"
    );
    assert!(camera.writes.is_empty());
    assert!(run(&mut camera, &["config", "apply", &name]).1.is_ok());
    assert_eq!(camera.property(0xD21E).current, Value::Unsigned(800));

    fs::write(&file, saved.replace("ILCE-7RM5", "ILCE-1"))?;
    let (_, result) = run(&mut camera, &["config", "apply", &name]);
    assert!(error(result).contains("is for ILCE-1"));
    fs::write(&file, "my notes")?;
    assert!(run(&mut camera, &["config", "save", &name]).1.is_err());
    assert_eq!(fs::read_to_string(&file)?, "my notes");
    Ok(())
}

#[test]
fn presets_hold_only_the_chosen_settings() -> std::io::Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    let run = |camera: &mut FakeCamera, arguments: &[&str]| run_in(home.path(), camera, arguments);
    assert_eq!(run_offline(home.path(), &["preset", "list"]).0, "");
    assert!(
        run(
            &mut camera,
            &["preset", "save", "portrait", "iso", "aperture"]
        )
        .1
        .is_ok()
    );
    assert_eq!(
        run_offline(home.path(), &["preset", "list"]).0,
        "portrait\n"
    );
    let (shown, _) = run_offline(home.path(), &["preset", "show", "portrait"]);
    assert_eq!(
        shown,
        "camera = \"ILCE-7RM5\"\n\n[settings]\naperture = \"2.8\"\niso = \"auto\"\n"
    );
    assert!(
        run(&mut camera, &["set", "iso=800", "drive=continuous-low"])
            .1
            .is_ok()
    );
    let (output, _) = run(&mut camera, &["preset", "apply", "portrait"]);
    assert_eq!(output, "iso: 800 -> auto\n");

    let rejected = |camera: &mut FakeCamera, arguments: &[&str]| error(run(camera, arguments).1);
    assert!(rejected(&mut camera, &["preset", "save", "portrait"]).contains("--replace"));
    assert!(rejected(&mut camera, &["preset", "save", "../x"]).contains("only letters"));
    assert!(rejected(&mut camera, &["preset", "save", "x", "shutter-speed"]).contains("right now"));
    assert!(rejected(&mut camera, &["preset", "save", "x", "nope"]).contains("unknown setting"));
    Ok(())
}

#[test]
fn a_session_left_open_is_recovered() {
    let mut camera = FakeCamera::a7r5();
    camera.session_open = true;
    assert_eq!(run(&mut camera, &["get", "iso"]).0, "auto\n");
    assert_eq!(camera.requests[..3], [0x1002, 0x1003, 0x1002]);
}

#[test]
fn assignments_need_a_name_and_a_value() {
    for text in ["iso", "=800", "iso="] {
        assert!(Cli::try_parse_from(["cdb", "set", text]).is_err(), "{text}");
    }
}

#[test]
fn watch_prints_value_and_access_changes() {
    let mut camera = FakeCamera::a7r5();
    let change = |value| {
        vec![
            (0xD21E, Value::Unsigned(value)),
            (0xD150, Value::Unsigned(1)),
        ]
    };
    camera.script.push_back(change(800));
    let (output, result) = run(&mut camera, &["watch", "--seconds", "0"]);
    assert!(result.is_ok());
    assert!(output.contains("0xd150  USB Power Supply") && output.contains("2 -> 1"));
    assert!(output.contains("0xd21e  iso") && output.contains("auto -> 800"));

    camera.script.push_back(change(100));
    let (output, _) = run(&mut camera, &["watch", "iso", "--seconds", "0", "--json"]);
    let json: Json = serde_json::from_str(&output).unwrap_or_default();
    assert_eq!(json["to"], "100");
    assert_eq!(camera.requests.last(), Some(&0x1003));
}

#[test]
fn learned_names_appear_in_props() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let text = "[0xd150]\nname = \"usb-power\"\n\n[0xd150.values]\n";
    fs::write(home.path().join("learned.toml"), text)?;
    let (output, _) = run_in(
        home.path(),
        &mut FakeCamera::a7r5(),
        &["props", "usb-power"],
    );
    assert!(output.contains("0xd150"));
    Ok(())
}

#[test]
fn settings_file_is_copied_without_writing_to_the_camera() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let target = home.path().join("backup.dat");
    let path = target.to_string_lossy().into_owned();
    let export = ["config", "export", &path];
    let mut camera = FakeCamera::a7r5();
    camera.settings_file = b"sony settings".to_vec();

    let (output, result) = run(&mut camera, &export);
    assert!(result.is_ok());
    assert!(output.starts_with("saved 13 bytes to "));
    assert_eq!(fs::read(&target)?, b"sony settings");
    assert!(camera.writes.is_empty());

    camera.settings_file = b"newer".to_vec();
    assert!(run(&mut camera, &export).1.is_err(), "never overwrites");
    assert_eq!(fs::read(&target)?, b"sony settings");
    Ok(())
}

#[test]
fn incomplete_or_unavailable_settings_file_is_not_saved() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let target = home.path().join("backup.dat");
    let path = target.to_string_lossy().into_owned();
    let export = ["config", "export", &path];
    let mut camera = FakeCamera::a7r5();
    let failed = |camera: &mut FakeCamera| error(run(camera, &export).1);
    assert!(failed(&mut camera).contains("0 bytes instead of 0"));
    camera.settings_file = vec![7; 10];
    camera.announced_size = Some(11);
    assert!(failed(&mut camera).contains("10 bytes instead of 11"));
    camera.announced_size = None;
    camera.refuse = Some((0x1009, 0x2019));
    assert!(failed(&mut camera).contains("0x2019"));

    camera.refuse = None;
    camera.requests.clear();
    camera.property(0xD271).current = Value::Unsigned(0);
    assert!(failed(&mut camera).contains("cannot save its settings now"));
    assert!(!camera.requests.contains(&0x1008));
    assert!(!target.exists());
    Ok(())
}

#[test]
fn shooting_first_makes_sure_the_cards_keep_every_photo() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let photos = home.path().join("new/photos");
    let directory = photos.to_string_lossy().into_owned();
    let mut camera = FakeCamera::a7r5();
    let photo = |name: &str| vec![(name.to_owned(), vec![1; 2_500_000])];
    camera.exposures = vec![photo("A.HIF"), photo("B.HIF")].into();
    let arguments = ["shoot", &directory, "--count", "2"];
    let (output, result) = run_in(home.path(), &mut camera, &arguments);
    assert!(result.is_ok(), "{result:?}");
    assert!(output.starts_with("save-to: computer -> both\n"));
    assert!(output.contains("A.HIF  (2.5 MB)\n") && output.contains("B.HIF"));
    assert_eq!(fs::read_dir(&photos)?.count(), 2);
    assert!(run_offline(home.path(), &["history"]).0.contains("save-to"));
    Ok(())
}

#[test]
fn only_the_computer_gets_photos_if_asked_and_the_setting_is_put_back() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let photos = home.path().join("new");
    let directory = photos.to_string_lossy().into_owned();
    let mut camera = FakeCamera::a7r5();
    camera.property(0xD222).current = Value::Unsigned(0x11);
    camera.exposures = vec![vec![("A.HIF".to_owned(), vec![1; 10])]].into();
    let arguments = ["shoot", &directory, "--only-computer"];
    let (_, result) = run_in(home.path(), &mut camera, &arguments);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(fs::read_dir(&photos)?.count(), 1);
    let saved_to: Vec<_> = camera
        .writes
        .iter()
        .filter(|(code, _)| *code == 0xD222)
        .map(|(_, value)| value.clone())
        .collect();
    assert_eq!(saved_to, [Value::Unsigned(0x1), Value::Unsigned(0x11)]);
    Ok(())
}

#[test]
fn a_camera_that_saved_to_the_computer_only_keeps_later_photos_on_the_cards() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let directory = home.path().to_string_lossy().into_owned();
    let mut camera = FakeCamera::a7r5();
    camera.property(0xD222).current = Value::Unsigned(0x1);
    camera.exposures = vec![vec![("A.HIF".to_owned(), vec![1; 10])]].into();
    let arguments = ["shoot", &directory, "--only-computer"];
    let (output, result) = run_in(home.path(), &mut camera, &arguments);
    assert!(result.is_ok(), "{result:?}");
    assert!(output.contains("save-to: computer -> both"), "{output}");
    assert_eq!(camera.property(0xD222).current, Value::Unsigned(0x11));
    Ok(())
}

#[test]
fn nothing_is_shot_if_the_place_for_photos_is_unclear_or_refused() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let directory = home.path().to_string_lossy().into_owned();
    let mut camera = FakeCamera::a7r5();
    camera.property(0xD222).current = Value::Unsigned(0x11);
    let twice = [
        "shoot",
        &directory,
        "--only-computer",
        "--with",
        "save-to=both",
    ];
    let (_, result) = run_in(home.path(), &mut camera, &twice);
    assert!(error(result).contains("either"));
    camera.ignore = Some(0xD222);
    let once = ["shoot", &directory, "--only-computer"];
    assert!(run_in(home.path(), &mut camera, &once).1.is_err());
    assert!(camera.controls.is_empty());
    Ok(())
}

#[test]
fn nothing_is_shot_if_the_cards_would_not_keep_it() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let directory = home.path().to_string_lossy().into_owned();
    let mut camera = FakeCamera::a7r5();
    camera.ignore = Some(0xD222);
    let (_, result) = run_in(home.path(), &mut camera, &["shoot", &directory]);
    assert!(error(result).contains("not changed"));
    assert!(camera.controls.is_empty());
    Ok(())
}

#[test]
fn tether_copies_photos_without_pressing_anything() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let directory = home.path().to_string_lossy().into_owned();
    let mut camera = FakeCamera::a7r5();
    camera.property(0xD222).current = Value::Unsigned(0x11);
    camera.photos = vec![("A.HIF".to_owned(), vec![1; 10])].into();
    let arguments = ["tether", &directory, "--seconds", "0", "--json"];
    let (output, result) = run_in(home.path(), &mut camera, &arguments);
    assert!(result.is_ok(), "{result:?}");
    let json: Json = serde_json::from_str(&output).unwrap_or_default();
    assert_eq!(json["bytes"], 10);
    assert!(camera.controls.is_empty() && camera.writes.is_empty());
    Ok(())
}

#[test]
fn a_pixel_shift_burst_is_copied_and_then_ordinary_photos_work_again() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let directory = home.path().join("new").to_string_lossy().into_owned();
    let mut camera = FakeCamera::a7r5();
    let before = camera.properties.clone();
    camera.pixel_shift_on(16);
    let (_, result) = run_in(home.path(), &mut camera, &["set", "steadyshot=on"]);
    assert!(error(result).contains("not changed"), "locked by the mode");

    let burst = ["shoot", &directory, "--pixel-shift", "--only-computer"];
    let (output, result) = run_in(home.path(), &mut camera, &burst);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(output.matches(".ARW").count(), 16);
    assert_eq!(fs::read_dir(&directory)?.count(), 16);
    assert_eq!(camera.controls.len(), 4, "one press and release");

    camera.pixel_shift_off();
    assert_eq!(camera.properties, before);
    camera.exposures = vec![vec![("A.HIF".to_owned(), vec![1; 10])]].into();
    let (output, result) = run_in(home.path(), &mut camera, &["shoot", &directory]);
    assert!(result.is_ok(), "{result:?}");
    assert!(output.contains("A.HIF"));
    Ok(())
}

#[test]
fn shooting_changes_nothing_if_pixel_shift_is_not_as_asked() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let directory = home.path().join("new").to_string_lossy().into_owned();
    let mut camera = FakeCamera::a7r5();
    let burst = ["shoot", &directory, "--pixel-shift"];
    let (_, result) = run_in(home.path(), &mut camera, &burst);
    assert!(error(result).contains("Shooting > Drive Mode > Pixel Shift"));

    camera.pixel_shift_on(4);
    let (_, result) = run_in(home.path(), &mut camera, &["shoot", &directory]);
    assert!(error(result).contains("`cdb shoot --pixel-shift`"));
    assert!(camera.controls.is_empty() && camera.writes.is_empty());
    assert!(!Path::new(&directory).exists());
    Ok(())
}

#[test]
fn a_pixel_shift_burst_cannot_be_repeated() {
    for option in ["--count", "--every"] {
        let arguments = ["cdb", "shoot", "--pixel-shift", option, "2"];
        assert!(Cli::try_parse_from(arguments).is_err(), "{option}");
    }
}

#[test]
fn tether_says_when_it_is_ready() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let directory = home.path().to_string_lossy().into_owned();
    let arguments = ["tether", &directory, "--seconds", "0"];
    let (output, result) = run_in(home.path(), &mut FakeCamera::a7r5(), &arguments);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        output,
        "save-to: computer -> both\nReady. Take photos on the camera; Ctrl-C stops.\n"
    );
    Ok(())
}

#[test]
fn changes_are_reported_as_json() -> io::Result<()> {
    let home = tempfile::tempdir()?;
    let mut camera = FakeCamera::a7r5();
    camera.ignore = Some(0xD21E);
    let arguments = ["set", "iso=800", "aperture=4", "--json"];
    let (output, result) = run_in(home.path(), &mut camera, &arguments);
    assert!(result.is_err());
    let json: Json = serde_json::from_str(&output).unwrap_or_default();
    assert_eq!(
        json["changes"],
        serde_json::json!([{"name": "aperture", "from": "2.8", "to": "4"}])
    );
    assert_eq!(json["failed"][0]["name"], "iso");
    assert!(json["failed"][0]["reason"].is_string());
    Ok(())
}
