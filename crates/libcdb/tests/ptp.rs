//! PTP decoding and session rules seen from outside the crate.

use std::io;

use libcdb::{
    ptp::{Reader, Session, Value, Wire},
    sony::Properties,
};

/// Replays fixed bytes and counts what is sent.
struct Replay<'a> {
    input: &'a [u8],
    sent: &'a mut usize,
}

impl Wire for Replay<'_> {
    fn send(&mut self, _: &[u8]) -> io::Result<()> {
        *self.sent += 1;
        Ok(())
    }

    fn receive(&mut self, buffer: &mut [u8]) -> io::Result<()> {
        io::Read::read_exact(&mut self.input, buffer)
    }
}

const OPENED: [u8; 12] = [12, 0, 0, 0, 3, 0, 0x01, 0x20, 0, 0, 0, 0];

#[test]
fn forbidden_operation_is_never_sent() {
    let mut sent = 0;
    let session = Session::open(Replay {
        input: &OPENED,
        sent: &mut sent,
    });
    let refused = session.and_then(|mut session| session.read(0x96F5, &[]));
    assert!(refused.is_err_and(|error| error.to_string().contains("allowlist")));
    assert_eq!(sent, 1);
}

#[test]
fn malformed_replies_are_rejected() {
    for (position, value) in [(0, 11), (3, 0xFF), (4, 1), (8, 9)] {
        let mut input = OPENED;
        input[position] = value;
        let mut sent = 0;
        let session = Session::open(Replay {
            input: &input,
            sent: &mut sent,
        });
        assert!(session.is_err(), "byte {position} set to {value}");
    }
}

#[test]
fn values_follow_their_data_type() {
    let value = |datatype, bytes: &[u8]| Reader::new(bytes).value(datatype).ok();
    assert_eq!(value(1, &[0xFF]), Some(Value::Signed(-1)));
    assert_eq!(value(2, &[0xFF]), Some(Value::Unsigned(255)));
    assert_eq!(
        value(5, &[0, 0, 0, 0x80]),
        Some(Value::Signed(-2_147_483_648))
    );
    assert_eq!(
        value(8, &[1, 0, 0, 0, 0, 0, 0, 1]),
        Some(Value::Unsigned((1 << 56) + 1))
    );
    assert_eq!(value(9, &[0xFF; 16]), Some(Value::Signed(-1)));
    assert_eq!(value(10, &[0xFF; 16]), Some(Value::Unsigned(u128::MAX)));
    let list = value(0x4004, &[2, 0, 0, 0, 1, 0, 2, 0]);
    assert_eq!(list.map(|list| list.to_string()).as_deref(), Some("[1, 2]"));
    assert_eq!(value(0x7777, &[0; 16]), None);
    assert_eq!(value(4, &[0]), None);
}

/// Replays fixed bytes and keeps what is sent.
struct Recorder<'a> {
    input: &'a [u8],
    sent: &'a mut Vec<u8>,
}

impl Wire for Recorder<'_> {
    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.sent.extend(bytes);
        Ok(())
    }

    fn receive(&mut self, buffer: &mut [u8]) -> io::Result<()> {
        io::Read::read_exact(&mut self.input, buffer)
    }
}

#[test]
fn requests_are_encoded_and_large_replies_accepted() {
    let size = 2 * 1024 * 1024;
    let mut input = OPENED.to_vec();
    input.extend((size + 12_u32).to_le_bytes());
    input.extend([2, 0, 0x09, 0x10, 1, 0, 0, 0]);
    input.resize(input.len() + 2 * 1024 * 1024, 7);
    input.extend([12, 0, 0, 0, 3, 0, 0x01, 0x20, 1, 0, 0, 0]);

    let mut sent = Vec::new();
    let data = Session::open(Recorder {
        input: &input,
        sent: &mut sent,
    })
    .and_then(|mut session| session.read(0x1009, &[0x0102]));
    assert!(data.is_ok_and(|data| data.len() == 2 * 1024 * 1024));
    assert_eq!(
        sent,
        [
            16, 0, 0, 0, 1, 0, 0x02, 0x10, 0, 0, 0, 0, 1, 0, 0, 0, // OpenSession(1)
            16, 0, 0, 0, 1, 0, 0x09, 0x10, 1, 0, 0, 0, 2, 1, 0, 0, // GetObject(0x102)
        ]
    );
}

proptest::proptest! {
    #[test]
    fn arbitrary_property_data_never_panics(
        data in proptest::collection::vec(proptest::num::u8::ANY, 0..300),
    ) {
        if let Ok(properties) = Properties::decode(&data) {
            let complete = usize::try_from(properties.announced) == Ok(properties.entries.len());
            proptest::prop_assert!(complete || properties.problem.is_some());
        }
    }
}

#[test]
fn a_real_connection_never_shortens_waits() {
    struct Real;
    impl Wire for Real {
        fn send(&mut self, _: &[u8]) -> io::Result<()> {
            Ok(())
        }
        fn receive(&mut self, _: &mut [u8]) -> io::Result<()> {
            Ok(())
        }
    }
    let wait = std::time::Duration::from_secs(10);
    assert_eq!(Real.scale(wait), wait);
}
