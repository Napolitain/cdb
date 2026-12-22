use std::io;

use clap::Parser;
use serde_json::Value as Json;

use super::{Cli, devices, query, select};
use crate::{
    ptp::{Result, Wire},
    usb::Listing,
};

/// Camera that answers each operation with prepared data and records requests.
#[derive(Default)]
struct FakeCamera {
    output: Vec<u8>,
    position: usize,
    properties: Vec<u8>,
    refuse: Option<u16>,
    requests: Vec<u16>,
}

impl FakeCamera {
    fn container(&mut self, kind: u16, code: u16, id: [u8; 4], payload: &[u8]) {
        let length = u32::try_from(payload.len() + 12).unwrap_or(u32::MAX);
        self.output.extend(length.to_le_bytes());
        self.output.extend(kind.to_le_bytes());
        self.output.extend(code.to_le_bytes());
        self.output.extend(id);
        self.output.extend(payload);
    }
}

impl Wire for &mut FakeCamera {
    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        let code = u16::from_le_bytes([bytes[6], bytes[7]]);
        let id = [bytes[8], bytes[9], bytes[10], bytes[11]];
        self.requests.push(code);
        let data = match code {
            0x1001 => Some(device_info()),
            0x9201 => Some(vec![0; 8]),
            0x9202 => Some(vec![
                0x2C, 1, 1, 0, 0, 0, 0x1E, 0xD2, 1, 0, 0, 0, 0xC1, 0xD2,
            ]),
            0x9209 => Some(self.properties.clone()),
            _ => None,
        };
        if self.refuse == Some(code) {
            self.container(3, 0x2019, id, &[]);
            return Ok(());
        }
        if let Some(data) = data {
            self.container(2, code, id, &data);
        }
        self.container(3, 0x2001, id, &[]);
        Ok(())
    }

    fn receive(&mut self, buffer: &mut [u8]) -> io::Result<()> {
        let end = self.position + buffer.len();
        let bytes = self
            .output
            .get(self.position..end)
            .ok_or(io::ErrorKind::UnexpectedEof)?;
        buffer.copy_from_slice(bytes);
        self.position = end;
        Ok(())
    }
}

fn text(value: &str) -> Vec<u8> {
    let units: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let mut bytes = vec![u8::try_from(units.len()).unwrap_or(u8::MAX)];
    bytes.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
    bytes
}

fn device_info() -> Vec<u8> {
    let mut data = vec![0; 8];
    data.push(0); // Empty extension description.
    data.extend([0, 0]);
    data.extend([1, 0, 0, 0, 0x01, 0x10]); // One operation.
    data.extend([0; 16]); // Four empty lists.
    for value in ["Sony", "ILCE-TEST", "4.00", "123"] {
        data.extend(text(value));
    }
    data
}

/// ISO with two lists, a locked range, and an unnamed text property.
fn sample_properties() -> Vec<u8> {
    let mut data = vec![3, 0, 0, 0, 0, 0, 0, 0];
    data.extend([0x1E, 0xD2, 6, 0, 1, 1]);
    data.extend([0, 0, 0, 0, 100, 0, 0, 0, 2]);
    data.extend([2, 0, 100, 0, 0, 0, 200, 0, 0, 0]);
    data.extend([1, 0, 144, 1, 0, 0]);
    data.extend([0x01, 0xD0, 3, 0, 1, 0]);
    data.extend([0, 0, 0xFE, 0xFF, 1, 0xF6, 0xFF, 10, 0, 1, 0]);
    data.extend([0x02, 0xD0, 0xFF, 0xFF, 0, 1, 0]);
    data.extend(text("hé"));
    data.push(0);
    data
}

fn run(camera: &mut FakeCamera, arguments: &[&str]) -> (String, Result<()>) {
    let cli = Cli::parse_from([&["cdb"], arguments].concat());
    let mut out = Vec::new();
    let result = query(camera, &cli, &mut out);
    (String::from_utf8_lossy(&out).into_owned(), result)
}

fn camera() -> FakeCamera {
    FakeCamera {
        properties: sample_properties(),
        ..FakeCamera::default()
    }
}

#[test]
fn info_reports_the_camera_and_closes_the_session() {
    let mut camera = camera();
    let (output, result) = run(&mut camera, &["info"]);
    assert!(result.is_ok());
    assert!(output.contains("Sony ILCE-TEST"));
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
    assert_eq!(json["model"], "ILCE-TEST");
    assert_eq!(json["sony_properties"][0], "0xd21e");
    assert_eq!(json["sony_controls"][0], "0xd2c1");
}

#[test]
fn props_json_keeps_values_access_and_choices() {
    let (output, result) = run(&mut camera(), &["props", "--json"]);
    assert!(result.is_ok());
    let json: Json = serde_json::from_str(&output).unwrap_or_default();
    let access: Vec<_> = (0..3).map(|index| &json[index]["access"]).collect();
    assert_eq!(access, ["locked", "ro", "rw"]);
    assert_eq!(json[0]["current"], -2);
    assert_eq!(json[0]["choices"]["min"], -10);
    assert_eq!(json[1]["current"], "hé");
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
    assert!(!output.contains("0xd001"));
    let (output, _) = run(&mut camera(), &["props", "--unknown"]);
    assert!(!output.contains("0xd21e"));
    assert!(output.contains("0xd001  locked"));
    assert!(output.contains("(-10..10 step 1)"));
}

#[test]
fn truncated_properties_are_shown_and_reported() {
    let mut camera = camera();
    camera.properties.truncate(50);
    let (output, result) = run(&mut camera, &["props"]);
    assert!(output.contains("0xd21e"));
    let message = result.err().map(|error| error.to_string());
    assert!(message.is_some_and(|message| message.contains("property 2 of 3")));
    assert_eq!(camera.requests.last(), Some(&0x1003));
}

#[test]
fn refusal_names_the_operation_and_still_closes() {
    let mut camera = camera();
    camera.refuse = Some(0x9209);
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
