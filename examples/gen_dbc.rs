//! Print the message section of the IMU database with cargo run --example gen_dbc.
//! Signal order determines the bit offsets. All fields here are little-endian.
use can_dbc::MessageId::{self, Extended};
use std::fmt::Write;

#[derive(Clone, Copy)]
enum Kind {
    U(usize),
    I(usize),
}

use Kind::{I, U};

impl Kind {
    fn bits(self) -> usize {
        let (U(n) | I(n)) = self;
        assert!((1..=64).contains(&n));
        n
    }
}

type Signal = (&'static str, Kind, &'static str);
type Message = (MessageId, &'static str, &'static [Signal]);

const FILTER: &[Signal] = &[("odr_div", U(8), ""), ("lp_div", U(8), "")];
const COMPLEMENTARY: &[Signal] = &[
    ("alpha", U(32), ""),
    ("odr", U(8), ""),
    ("output_type", U(8), ""),
];
const ANGLES: &[Signal] = &[("pitch", U(32), "degrees"), ("roll", U(32), "degrees")];
const AXES: &[Signal] = &[("x", I(16), ""), ("y", I(16), ""), ("z", I(16), "")];

const MESSAGES: &[Message] = &[
    (Extended(0x00102), "SetDeviceId", &[("id", U(32), "")]),
    (
        Extended(0x00202),
        "SetCanBitrate",
        &[("can_bitrate", U(8), "")],
    ),
    (Extended(0xfff02), "GetProductInfo", &[]),
    (
        Extended(0x00002),
        "ProductInfo",
        &[
            ("part_no", U(32), ""),
            ("patch", U(16), ""),
            ("minor", U(8), ""),
            ("major", U(8), ""),
        ],
    ),
    (Extended(0x90002), "Status", &[("status", U(8), "")]),
    (Extended(0x90102), "ClearStatus", &[]),
    (Extended(0x00302), "WriteToFlash", &[]),
    (Extended(0x91002), "Ack", &[("ident", U(32), "")]),
    (Extended(0x90302), "Nack", &[("status", U(8), "")]),
    (Extended(0x99802), "SoftReset", &[]),
    (Extended(0x99902), "Reboot", &[]),
    (
        Extended(0x90202),
        "SetStatusRate",
        &[("status_rate", U(8), "")],
    ),
    (
        Extended(0x10102),
        "ScalingFactors",
        &[("accel_scale", U(32), ""), ("gyro_scale", U(32), "")],
    ),
    (Extended(0x10202), "DoGyroCalibration", &[]),
    (Extended(0x10302), "SetComplementaryFilter", COMPLEMENTARY),
    (Extended(0x10402), "SetAccelFilter", FILTER),
    (Extended(0x10502), "SetGyroFilter", FILTER),
    (
        Extended(0x10602),
        "SetAccelResolution",
        &[("full_scale", U(8), "")],
    ),
    (
        Extended(0x10702),
        "SetGyroResolution",
        &[("full_scale", U(8), "")],
    ),
    (Extended(0x10802), "SetDeviceOrientation", ANGLES),
    (Extended(0x40102), "DeviceId", &[("id", U(8), "")]),
    (Extended(0x40202), "GyroFilter", FILTER),
    (Extended(0x40302), "AccelFilter", FILTER),
    (
        Extended(0x40402),
        "AccelResolution",
        &[("full_scale", U(8), "")],
    ),
    (
        Extended(0x40502),
        "GyroResolution",
        &[("full_scale", U(8), "")],
    ),
    (Extended(0x40602), "ComplementaryFilter", COMPLEMENTARY),
    (Extended(0x40702), "GetScalingFactors", &[]),
    (Extended(0x40802), "GetConfig", &[]),
    (Extended(0x40902), "GetSensorFreqFine", &[]),
    (Extended(0x41002), "SensorFreqFine", &[("fine", U(32), "")]),
    (Extended(0x41102), "GyroBias", AXES),
    (Extended(0x41202), "CanSpeed", &[("can_bitrate", U(8), "")]),
    (Extended(0x41302), "DeviceOrientation", ANGLES),
    (
        Extended(0x41402),
        "StatusRate",
        &[("status_rate", U(8), "")],
    ),
    (Extended(0x80102), "GyroData", AXES),
    (Extended(0x80202), "AccelData", AXES),
    (Extended(0x80302), "TiltAngles", ANGLES),
    (
        Extended(0x80402),
        "QuatWX",
        &[("w", U(32), ""), ("x", U(32), "")],
    ),
    (
        Extended(0x80502),
        "QuatYZ",
        &[("y", U(32), ""), ("z", U(32), "")],
    ),
];

fn generate(messages: &[Message]) -> String {
    let mut dbc = String::new();
    for &(id, name, signals) in messages {
        assert!(match id {
            Extended(id) => id <= 0x1fff_ffff,
            MessageId::Standard(id) => id <= 0x7ff,
        });
        let raw_id = id.raw();
        let bytes = signals
            .iter()
            .map(|(_, kind, _)| kind.bits())
            .sum::<usize>()
            .div_ceil(8);
        writeln!(dbc, "BO_ {raw_id} {name}: {bytes} Vector__XXX").unwrap();
        let mut offset = 0;
        for &(signal, kind, unit) in signals {
            let sign = if matches!(kind, I(_)) { '-' } else { '+' };
            let bits = kind.bits();
            writeln!(
                dbc,
                "    SG_ {signal} : {offset}|{bits}@1{sign} (1,0) [0|0] \"{unit}\" Vector__XXX"
            )
            .unwrap();
            offset += bits;
        }
        dbc.push('\n');
    }
    dbc
}

fn main() {
    println!("{}", generate(MESSAGES));
}

#[test]
fn matches_imu_message_section() {
    let file = include_str!("imu.dbc").replace("\r\n", "\n");
    let start = file.find("\nBO_ ").unwrap() + 1;
    let end = file.find("\nBA_DEF_DEF_ ").unwrap() + 1;
    assert_eq!(generate(MESSAGES), &file[start..end]);
}

#[test]
fn standard_ids_do_not_set_the_extended_flag() {
    assert_eq!(
        generate(&[(MessageId::Standard(0x123), "Ping", &[])]),
        "BO_ 291 Ping: 0 Vector__XXX\n\n"
    );
}
