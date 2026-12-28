//! Documented meanings of setting values.
//!
//! Derived from darkgrade's Sony definitions
//! (<https://github.com/darkgrade/darkgrade>, Apache-2.0), with labels shortened
//! for the command line. The second half comes from Sony's "Camera Control PTP 3
//! Reference" 1.4.0, which also agrees with the first half.

/// Values of a setting and their labels.
pub type Labels = &'static [(u32, &'static str)];

pub const ASPECT_RATIO: Labels = &[(0x1, "3:2"), (0x2, "16:9"), (0x3, "4:3"), (0x4, "1:1")];

pub const AUDIO: Labels = &[(0x0, "off"), (0x1, "on")];

pub const CREATIVE_LOOK: Labels = &[
    (0x1, "standard"),
    (0x2, "portrait"),
    (0x3, "neutral"),
    (0x4, "vivid"),
    (0x5, "vivid-2"),
    (0x6, "film"),
    (0x7, "instant"),
    (0x8, "soft-highkey"),
    (0x9, "monochrome"),
    (0xA, "sepia"),
    (0xB, "film-2"),
    (0xC, "film-3"),
    (0x101, "custom-look-1"),
    (0x102, "custom-look-2"),
    (0x103, "custom-look-3"),
    (0x104, "custom-look-4"),
    (0x105, "custom-look-5"),
    (0x106, "custom-look-6"),
];

pub const DRIVE: Labels = &[
    (0x1, "single"),
    (0x10002, "continuous-high"),
    (0x18010, "continuous-high+"),
    (0x18011, "continuous-high-live"),
    (0x18012, "continuous-low"),
    (0x18013, "continuous"),
    (0x18014, "continuous-speed-priority"),
    (0x18015, "continuous-mid"),
    (0x18016, "continuous-mid-live"),
    (0x18017, "continuous-low-live"),
    (0x20003, "timelapse"),
    (0x38003, "self-timer-5s"),
    (0x38004, "self-timer-10s"),
    (0x38005, "self-timer-2s"),
    (0x4C237, "bracket-continuous-0.3ev-2-plus"),
    (0x4C23F, "bracket-continuous-0.3ev-2-minus"),
    (0x48337, "bracket-continuous-0.3ev-3"),
    (0x48537, "bracket-continuous-0.3ev-5"),
    (0x48737, "bracket-continuous-0.3ev-7"),
    (0x48937, "bracket-continuous-0.3ev-9"),
    (0x4C257, "bracket-continuous-0.5ev-2-plus"),
    (0x4C25F, "bracket-continuous-0.5ev-2-minus"),
    (0x48357, "bracket-continuous-0.5ev-3"),
    (0x48557, "bracket-continuous-0.5ev-5"),
    (0x48757, "bracket-continuous-0.5ev-7"),
    (0x48957, "bracket-continuous-0.5ev-9"),
    (0x4C277, "bracket-continuous-0.7ev-2-plus"),
    (0x4C27F, "bracket-continuous-0.7ev-2-minus"),
    (0x48377, "bracket-continuous-0.7ev-3"),
    (0x48577, "bracket-continuous-0.7ev-5"),
    (0x48777, "bracket-continuous-0.7ev-7"),
    (0x48977, "bracket-continuous-0.7ev-9"),
    (0x4C211, "bracket-continuous-1ev-2-plus"),
    (0x4C219, "bracket-continuous-1ev-2-minus"),
    (0x48311, "bracket-continuous-1ev-3"),
    (0x48511, "bracket-continuous-1ev-5"),
    (0x48711, "bracket-continuous-1ev-7"),
    (0x48911, "bracket-continuous-1ev-9"),
    (0x4C241, "bracket-continuous-1.3ev-2-plus"),
    (0x4C249, "bracket-continuous-1.3ev-2-minus"),
    (0x48341, "bracket-continuous-1.3ev-3"),
    (0x48541, "bracket-continuous-1.3ev-5"),
    (0x48741, "bracket-continuous-1.3ev-7"),
    (0x4C261, "bracket-continuous-1.5ev-2-plus"),
    (0x4C269, "bracket-continuous-1.5ev-2-minus"),
    (0x48361, "bracket-continuous-1.5ev-3"),
    (0x48561, "bracket-continuous-1.5ev-5"),
    (0x48761, "bracket-continuous-1.5ev-7"),
    (0x4C281, "bracket-continuous-1.7ev-2-plus"),
    (0x4C289, "bracket-continuous-1.7ev-2-minus"),
    (0x48381, "bracket-continuous-1.7ev-3"),
    (0x48581, "bracket-continuous-1.7ev-5"),
    (0x48781, "bracket-continuous-1.7ev-7"),
    (0x4C221, "bracket-continuous-2ev-2-plus"),
    (0x4C229, "bracket-continuous-2ev-2-minus"),
    (0x48321, "bracket-continuous-2ev-3"),
    (0x48521, "bracket-continuous-2ev-5"),
    (0x48721, "bracket-continuous-2ev-7"),
    (0x4C251, "bracket-continuous-2.3ev-2-plus"),
    (0x4C259, "bracket-continuous-2.3ev-2-minus"),
    (0x48351, "bracket-continuous-2.3ev-3"),
    (0x48551, "bracket-continuous-2.3ev-5"),
    (0x4C271, "bracket-continuous-2.5ev-2-plus"),
    (0x4C279, "bracket-continuous-2.5ev-2-minus"),
    (0x48371, "bracket-continuous-2.5ev-3"),
    (0x48571, "bracket-continuous-2.5ev-5"),
    (0x4C291, "bracket-continuous-2.7ev-2-plus"),
    (0x4C299, "bracket-continuous-2.7ev-2-minus"),
    (0x48391, "bracket-continuous-2.7ev-3"),
    (0x48591, "bracket-continuous-2.7ev-5"),
    (0x4C231, "bracket-continuous-3ev-2-plus"),
    (0x4C239, "bracket-continuous-3ev-2-minus"),
    (0x48331, "bracket-continuous-3ev-3"),
    (0x48531, "bracket-continuous-3ev-5"),
    (0x5C236, "bracket-single-0.3ev-2-plus"),
    (0x5C23E, "bracket-single-0.3ev-2-minus"),
    (0x58336, "bracket-single-0.3ev-3"),
    (0x58536, "bracket-single-0.3ev-5"),
    (0x58736, "bracket-single-0.3ev-7"),
    (0x58936, "bracket-single-0.3ev-9"),
    (0x5C256, "bracket-single-0.5ev-2-plus"),
    (0x5C25E, "bracket-single-0.5ev-2-minus"),
    (0x58356, "bracket-single-0.5ev-3"),
    (0x58556, "bracket-single-0.5ev-5"),
    (0x58756, "bracket-single-0.5ev-7"),
    (0x58956, "bracket-single-0.5ev-9"),
    (0x5C276, "bracket-single-0.7ev-2-plus"),
    (0x5C27E, "bracket-single-0.7ev-2-minus"),
    (0x58376, "bracket-single-0.7ev-3"),
    (0x58576, "bracket-single-0.7ev-5"),
    (0x58776, "bracket-single-0.7ev-7"),
    (0x58976, "bracket-single-0.7ev-9"),
    (0x5C210, "bracket-single-1ev-2-plus"),
    (0x5C218, "bracket-single-1ev-2-minus"),
    (0x58310, "bracket-single-1ev-3"),
    (0x58510, "bracket-single-1ev-5"),
    (0x58710, "bracket-single-1ev-7"),
    (0x58910, "bracket-single-1ev-9"),
    (0x5C240, "bracket-single-1.3ev-2-plus"),
    (0x5C248, "bracket-single-1.3ev-2-minus"),
    (0x58340, "bracket-single-1.3ev-3"),
    (0x58540, "bracket-single-1.3ev-5"),
    (0x58740, "bracket-single-1.3ev-7"),
    (0x5C260, "bracket-single-1.5ev-2-plus"),
    (0x5C268, "bracket-single-1.5ev-2-minus"),
    (0x58360, "bracket-single-1.5ev-3"),
    (0x58560, "bracket-single-1.5ev-5"),
    (0x58760, "bracket-single-1.5ev-7"),
    (0x5C280, "bracket-single-1.7ev-2-plus"),
    (0x5C288, "bracket-single-1.7ev-2-minus"),
    (0x58380, "bracket-single-1.7ev-3"),
    (0x58580, "bracket-single-1.7ev-5"),
    (0x58780, "bracket-single-1.7ev-7"),
    (0x5C220, "bracket-single-2ev-2-plus"),
    (0x5C228, "bracket-single-2ev-2-minus"),
    (0x58320, "bracket-single-2ev-3"),
    (0x58520, "bracket-single-2ev-5"),
    (0x58720, "bracket-single-2ev-7"),
    (0x5C250, "bracket-single-2.3ev-2-plus"),
    (0x5C258, "bracket-single-2.3ev-2-minus"),
    (0x58350, "bracket-single-2.3ev-3"),
    (0x58550, "bracket-single-2.3ev-5"),
    (0x5C270, "bracket-single-2.5ev-2-plus"),
    (0x5C278, "bracket-single-2.5ev-2-minus"),
    (0x58370, "bracket-single-2.5ev-3"),
    (0x58570, "bracket-single-2.5ev-5"),
    (0x5C290, "bracket-single-2.7ev-2-plus"),
    (0x5C298, "bracket-single-2.7ev-2-minus"),
    (0x58390, "bracket-single-2.7ev-3"),
    (0x58590, "bracket-single-2.7ev-5"),
    (0x5C230, "bracket-single-3ev-2-plus"),
    (0x5C238, "bracket-single-3ev-2-minus"),
    (0x58330, "bracket-single-3ev-3"),
    (0x58530, "bracket-single-3ev-5"),
    (0x68018, "white-balance-bracket-low"),
    (0x68028, "white-balance-bracket-high"),
    (0x78019, "dro-bracket-low"),
    (0x78029, "dro-bracket-high"),
    (0x7801A, "lpf-bracket"),
    (0x7800A, "remote-commander"),
    (0x7800B, "mirror-up"),
    (0x78006, "self-portrait-1-person"),
    (0x78007, "self-portrait-2-people"),
    (0x88008, "continuous-self-timer-3-frames"),
    (0x88009, "continuous-self-timer-5-frames"),
    (0x8800C, "continuous-self-timer-3-frames-5s"),
    (0x8800D, "continuous-self-timer-5-frames-5s"),
    (0x8800E, "continuous-self-timer-3-frames-2s"),
    (0x8800F, "continuous-self-timer-5-frames-2s"),
    (0x98030, "spot-burst-low"),
    (0x98031, "spot-burst-mid"),
    (0x98032, "spot-burst-high"),
    (0xA8040, "focus-bracket"),
];

pub const EYE: Labels = &[(0x1, "auto"), (0x2, "right-eye"), (0x3, "left-eye")];

pub const FILE_FORMAT: Labels = &[
    (0x1, "raw"),
    (0x2, "raw+jpeg"),
    (0x3, "jpeg"),
    // Not in darkgrade. An A7R V set to HEIF reports 5 and offers 1, 4 and 5, where
    // its menu offers RAW, RAW & HEIF and HEIF.
    (0x4, "raw+heif"),
    (0x5, "heif"),
];

pub const FLASH: Labels = &[
    (0x1, "auto"),
    (0x2, "off"),
    (0x3, "fill"),
    (0x8001, "slow-sync"),
    (0x8003, "rear-sync"),
];

pub const FOCUS_AREA: Labels = &[
    (0x1, "wide"),
    (0x2, "zone"),
    (0x3, "center"),
    (0x101, "flexible-spot-s"),
    (0x102, "flexible-spot-m"),
    (0x103, "flexible-spot-l"),
    (0x104, "expand-flexible-spot"),
    (0x105, "flexible-spot"),
    (0x106, "flexible-spot-xs"),
    (0x107, "flexible-spot-xl"),
    (0x1101, "flexible-spot-free-size-1"),
    (0x1102, "flexible-spot-free-size-2"),
    (0x1103, "flexible-spot-free-size-3"),
    (0x201, "lock-on-af-wide"),
    (0x202, "lock-on-af-zone"),
    (0x203, "lock-on-af-center"),
    (0x204, "lock-on-af-flexible-spot-s"),
    (0x205, "lock-on-af-flexible-spot-m"),
    (0x206, "lock-on-af-flexible-spot-l"),
    (0x207, "lock-on-af-expand-flexible-spot"),
    (0x208, "lock-on-af-flexible-spot"),
    (0x209, "lock-on-af-flexible-spot-xs"),
    (0x20A, "lock-on-af-flexible-spot-xl"),
    (0x1201, "lock-on-af-flexible-spot-free-size-1"),
    (0x1202, "lock-on-af-flexible-spot-free-size-2"),
    (0x1203, "lock-on-af-flexible-spot-free-size-3"),
    (0x301, "tracking-flexible-spot-s"),
    (0x302, "tracking-flexible-spot-m"),
    (0x303, "tracking-flexible-spot-l"),
    (0x304, "tracking-expand-flexible-spot"),
];

pub const FOCUS_MODE: Labels = &[
    (0x1, "manual"),
    (0x2, "af-s"),
    (0x8004, "af-c"),
    (0x8005, "af-a"),
    (0x8006, "dmf"),
    (0x8007, "manual-reverse"),
    (0x8008, "af-d"),
    (0x8009, "preset-focus"),
];

pub const FRAME_RATE: Labels = &[
    (0x1, "120p"),
    (0x2, "100p"),
    (0x3, "60p"),
    (0x4, "50p"),
    (0x5, "30p"),
    (0x6, "25p"),
    (0x7, "24p"),
    (0x8, "23.98p"),
    (0x9, "29.97p"),
    (0xA, "59.94p"),
    (0xB, "19.98p"),
    (0xC, "14.99p"),
    (0xD, "12.50p"),
    (0xE, "12.00p"),
    (0xF, "11.99p"),
    (0x10, "10.00p"),
    (0x11, "9.99p"),
    (0x12, "6.00p"),
    (0x13, "5.99p"),
    (0x14, "5.00p"),
    (0x15, "4.995p"),
    (0x16, "24.00p"),
    (0x17, "119.88p"),
    (0x41, "120i"),
    (0x42, "100i"),
    (0x43, "60i"),
    (0x44, "50i"),
    (0x45, "30i"),
    (0x46, "25i"),
];

/// From Sony's "Camera Control PTP 3 Reference", page 355.
pub const HIGH_ISO_NR: Labels = &[(0x1, "off"), (0x2, "low"), (0x3, "normal"), (0x4, "high")];

pub const IMAGE_SIZE: Labels = &[(0x1, "large"), (0x2, "medium"), (0x3, "small")];

pub const JPEG_QUALITY: Labels = &[
    (0x1, "extra-fine"),
    (0x2, "fine"),
    (0x3, "standard"),
    (0x4, "light"),
];

pub const LIVE_VIEW_QUALITY: Labels = &[(0x1, "low"), (0x2, "high")];

pub const METERING: Labels = &[
    (0x8001, "multi"),
    (0x8002, "center"),
    (0x8003, "entire-screen-avg"),
    (0x8004, "spot-standard"),
    (0x8005, "spot-large"),
    (0x8006, "highlight"),
];

pub const MODE: Labels = &[
    (0x1, "manual"),
    (0x10002, "program-auto"),
    (0x20003, "aperture-priority"),
    (0x30004, "shutter-priority"),
    (0x5, "program-creative"),
    (0x6, "program-action"),
    (0x7, "portrait"),
    (0x48000, "auto"),
    (0x48001, "auto-plus"),
    (0x78050, "movie-program-auto"),
    (0x78051, "movie-aperture-priority"),
    (0x78052, "movie-shutter-priority"),
    (0x78053, "movie-manual"),
    (0x78054, "movie-scene"),
    (0xA8088, "movie"),
    (0xA8089, "still"),
    (0xB808A, "movie-/-s-q-flexible-exposure"),
    (0x78090, "movie-flexible-exposure"),
    (0x98059, "s-q-program-auto"),
    (0x9805A, "s-q-aperture-priority"),
    (0x9805B, "s-q-shutter-priority"),
    (0x9805C, "s-q-manual"),
    (0x9805D, "s-q-auto"),
    (0x98091, "s-q-flexible-exposure"),
    (0xC8092, "interval-movie-flexible-exposure"),
    (0xC8093, "interval-movie-program-auto"),
    (0xC8094, "interval-movie-aperture-priority"),
    (0xC8095, "interval-movie-shutter-priority"),
    (0xC8096, "interval-movie-manual"),
    (0xC8097, "interval-movie-auto"),
];

pub const MOVIE_FORMAT: Labels = &[
    (0x3, "avchd"),
    (0x8, "xavc-s-4k"),
    (0x9, "xavc-s-hd"),
    (0xA, "xavc-hs-8k"),
    (0xB, "xavc-hs-4k"),
    (0xC, "xavc-s-4k-new"),
    (0xD, "xavc-s-hd-new"),
    (0xE, "xavc-s-i-4k"),
    (0xF, "xavc-s-i-hd"),
    // From Sony's reference.
    (0x1, "dvd"),
    (0x2, "m2ps"),
    (0x4, "mp4"),
    (0x5, "dv"),
    (0x6, "xavc"),
    (0x7, "mxf"),
    (0x10, "xavc-i"),
    (0x11, "xavc-l"),
    (0x12, "xavc-proxy"),
    (0x13, "xavc-hs-hd"),
    (0x14, "xavc-s-i-dci-4k"),
    (0x15, "xavc-h-i-hq"),
    (0x16, "xavc-h-i-sq"),
    (0x17, "xavc-h-l"),
    (0x18, "x-ocn-xt"),
    (0x19, "x-ocn-st"),
    (0x1A, "x-ocn-lt"),
    (0x1B, "xavc-hs-l-422"),
    (0x1C, "xavc-hs-l-420"),
    (0x1D, "xavc-s-l-422"),
    (0x1E, "xavc-s-l-420"),
    (0x1F, "xavc-s-i-422"),
    (0x20, "mpeg-hd-422"),
];

pub const MOVIE_QUALITY: Labels = &[
    (0x1, "60p-50m-xavc-s"),
    (0x2, "30p-50m-xavc-s"),
    (0x3, "24p-50m-xavc-s"),
    (0x4, "50p-50m-xavc-s"),
    (0x5, "25p-50m-xavc-s"),
    (0x6, "60i-24m-fx-avchd"),
    (0x7, "50i-24m-fx-avchd"),
    (0x8, "60i-17m-fh-avchd"),
    (0x9, "50i-17m-fh-avchd"),
    (0xA, "60p-28m-ps-avchd"),
    (0xB, "50p-28m-ps-avchd"),
    (0xC, "24p-24m-fx-avchd"),
    (0xD, "25p-24m-fx-avchd"),
    (0xE, "24p-17m-fh-avchd"),
    (0xF, "25p-17m-fh-avchd"),
    (0x10, "720-120p-50m-xavc-s"),
    (0x11, "720-100p-50m-xavc-s"),
    (0x12, "1080-30p-16m-mp4"),
    (0x13, "1080-25p-16m-mp4"),
    (0x14, "720-30p-6m-mp4"),
    (0x15, "720-25p-6m-mp4"),
    (0x16, "1080-60p-28m-mp4"),
    (0x17, "1080-50p-28m-mp4"),
    (0x18, "60p-25m-xavc-s-hd"),
    (0x19, "50p-25m-xavc-s-hd"),
    (0x1A, "30p-16m-xavc-s-hd"),
    (0x1B, "25p-16m-xavc-s-hd"),
    (0x1C, "1080-120p-100m-xavc-s-hd"),
    (0x1D, "1080-100p-100m-xavc-s-hd"),
    (0x1E, "1080-120p-60m-xavc-s-hd"),
    (0x1F, "1080-100p-60m-xavc-s-hd"),
    (0x20, "30p-100m-xavc-s-4k"),
    (0x21, "25p-100m-xavc-s-4k"),
    (0x22, "24p-100m-xavc-s-4k"),
    (0x23, "30p-60m-xavc-s-4k"),
    (0x24, "25p-60m-xavc-s-4k"),
    (0x25, "24p-60m-xavc-s-4k"),
    (0x26, "600m-4:2:2-10-bit"),
    (0x27, "500m-4:2:2-10-bit"),
    (0x28, "400m-4:2:0-10-bit"),
    (0x29, "300m-4:2:2-10-bit"),
    (0x2A, "280m-4:2:2-10-bit"),
    (0x2B, "250m-4:2:2-10-bit"),
    (0x2C, "240m-4:2:2-10-bit"),
    (0x2D, "222m-4:2:2-10-bit"),
    (0x2E, "200m-4:2:2-10-bit"),
    (0x2F, "200m-4:2:0-10-bit"),
    (0x30, "200m-4:2:0-8-bit"),
    (0x31, "185m-4:2:2-10-bit"),
    (0x32, "150m-4:2:0-10-bit"),
    (0x33, "150m-4:2:0-8-bit"),
    (0x34, "140m-4:2:2-10-bit"),
    (0x35, "111m-4:2:2-10-bit"),
    (0x36, "100m-4:2:2-10-bit"),
    (0x37, "100m-4:2:0-10-bit"),
    (0x38, "100m-4:2:0-8-bit"),
    (0x39, "93m-4:2:2-10-bit"),
    (0x3A, "89m-4:2:2-10-bit"),
    (0x3B, "75m-4:2:0-10-bit"),
    (0x3C, "60m-4:2:0-8-bit"),
    (0x3D, "50m-4:2:2-10-bit"),
    (0x3E, "50m-4:2:0-10-bit"),
    (0x3F, "50m-4:2:0-8-bit"),
    (0x40, "45m-4:2:0-10-bit"),
    (0x41, "30m-4:2:0-10-bit"),
    (0x42, "25m-4:2:0-8-bit"),
    (0x43, "16m-4:2:0-8-bit"),
    (0x44, "520m-4:2:2-10-bit"),
    (0x45, "260m-4:2:2-10-bit"),
];

pub const MOVIE_STEADYSHOT: Labels = &[
    (0x1, "off"),
    (0x2, "standard"),
    (0x3, "active"),
    (0x4, "dynamic-active"),
];

pub const OFF_ON: Labels = &[(0x1, "off"), (0x2, "on")];

pub const PICTURE_PROFILE: Labels = &[
    (0x0, "off"),
    (0x1, "pp1"),
    (0x2, "pp2"),
    (0x3, "pp3"),
    (0x4, "pp4"),
    (0x5, "pp5"),
    (0x6, "pp6"),
    (0x7, "pp7"),
    (0x8, "pp8"),
    (0x9, "pp9"),
    (0xA, "pp10"),
    (0xB, "pp11"),
    (0x41, "pp-lut-1"),
    (0x42, "pp-lut-2"),
    (0x43, "pp-lut-3"),
    (0x44, "pp-lut-4"),
];

pub const RAW_COMPRESSION: Labels = &[
    (0x1, "compressed"),
    (0x2, "lossless-l"),
    (0x3, "lossless-m"),
    (0x4, "lossless-s"),
    (0x5, "uncompressed"),
    (0x6, "lossless"),
    // From Sony's reference.
    (0x7, "compressed-hq"),
];

pub const SHUTTER_TYPE: Labels = &[(0x1, "auto"), (0x2, "mechanical"), (0x3, "electronic")];

pub const SUBJECT: Labels = &[
    (0x1, "person"),
    (0x2, "animal+bird"),
    (0x3, "animal"),
    (0x4, "bird"),
    (0x5, "insect"),
    (0x6, "car/train"),
    (0x7, "plane"),
    (0xFFFF, "auto"),
];

pub const WHITE_BALANCE: Labels = &[
    (0x2, "auto"),
    (0x4, "daylight"),
    (0x8011, "shade"),
    (0x8010, "cloudy"),
    (0x6, "tungsten"),
    (0x8001, "fluorescent-warm-white"),
    (0x8002, "fluorescent-cool-white"),
    (0x8003, "fluorescent-day-white"),
    (0x8004, "fluorescent-daylight"),
    (0x7, "flash"),
    (0x8030, "underwater-auto"),
    (0x8012, "color-temperature"),
    (0x8020, "custom-1"),
    (0x8021, "custom-2"),
    (0x8022, "custom-3"),
    (0x8023, "custom"),
];

pub const ZOOM_RANGE: Labels = &[
    (0x1, "optical-zoom-only"),
    (0x3, "clear-image-zoom"),
    (0x4, "digital-zoom"),
];

pub const APS_C: Labels = &[(0x1, "off"), (0x2, "on"), (0x3, "auto")];

pub const SLOT_RECORDING: Labels = &[
    (0x1, "slot-1"),
    (0x2, "slot-2"),
    (0x101, "both"),
    (0x102, "sort"),
];

pub const MOVIE_SLOT_RECORDING: Labels = &[(0x1, "slot-1"), (0x2, "slot-2"), (0x101, "both")];

pub const HEIF_FORMAT: Labels = &[(0x1, "jpeg"), (0x2, "heif-4:2:2"), (0x3, "heif-4:2:0")];

pub const COLOR_SPACE: Labels = &[(0x1, "srgb"), (0x2, "adobe-rgb")];

pub const SILENT_APERTURE_DRIVE: Labels = &[
    (0x1, "not-target"),
    (0x2, "standard"),
    (0x3, "silent-priority"),
];

pub const SILENT_SHUTTER_POWER_OFF: Labels = &[(0x1, "not-target"), (0x2, "off")];

pub const RELEASE_WITHOUT_LENS: Labels = &[(0x1, "disable"), (0x2, "enable")];

pub const BRACKET_ORDER: Labels = &[(0x1, "0-minus-plus"), (0x2, "minus-0-plus")];

pub const FOCUS_BRACKET_ORDER: Labels = &[(0x1, "0-minus-plus"), (0x2, "0-plus")];

pub const FOCUS_BRACKET_FOLDER: Labels = &[(0x1, "current-folder"), (0x2, "new-folder")];

pub const INTERVAL_AE_TRACKING: Labels = &[(0x1, "off"), (0x2, "low"), (0x3, "mid"), (0x4, "high")];

pub const PIXEL_SHIFT_INTERVAL: Labels = &[
    (0x0, "0s"),
    (0x1, "1s"),
    (0x2, "2s"),
    (0x3, "3s"),
    (0x4, "4s"),
    (0x5, "5s"),
    (0xA, "10s"),
    (0xF, "15s"),
    (0x1E, "30s"),
    (0xFFFF, "shortest"),
];

pub const ISO_AUTO_SHUTTER_MODE: Labels = &[(0x1, "preset"), (0x2, "manual")];

pub const ISO_AUTO_SHUTTER: Labels = &[
    (0x1, "slower"),
    (0x2, "slow"),
    (0x3, "standard"),
    (0x4, "fast"),
    (0x5, "faster"),
];

pub const AWB_PRIORITY: Labels = &[(0x1, "standard"), (0x2, "ambience"), (0x3, "white")];

pub const DRO: Labels = &[
    (0x1, "off"),
    (0x2, "on"),
    (0x10, "plus"),
    (0x11, "level-1"),
    (0x12, "level-2"),
    (0x13, "level-3"),
    (0x14, "level-4"),
    (0x15, "level-5"),
    (0x1F, "auto"),
    (0x20, "hdr-auto"),
    (0x21, "hdr-1ev"),
    (0x22, "hdr-2ev"),
    (0x23, "hdr-3ev"),
    (0x24, "hdr-4ev"),
    (0x25, "hdr-5ev"),
    (0x26, "hdr-6ev"),
];

pub const PROFILE_GAMMA: Labels = &[
    (0x1, "movie"),
    (0x2, "still"),
    (0x3, "s-cinetone"),
    (0x101, "cine1"),
    (0x102, "cine2"),
    (0x103, "cine3"),
    (0x104, "cine4"),
    (0x201, "itu709"),
    (0x202, "itu709-800%"),
    (0x302, "s-log2"),
    (0x303, "s-log3"),
    (0x401, "hlg"),
    (0x402, "hlg1"),
    (0x403, "hlg2"),
    (0x404, "hlg3"),
];

pub const PROFILE_BLACK_GAMMA_RANGE: Labels = &[(0x1, "wide"), (0x2, "middle"), (0x3, "narrow")];

pub const PROFILE_KNEE_MODE: Labels = &[(0x1, "auto"), (0x2, "manual")];

pub const PROFILE_KNEE_AUTO_SENSITIVITY: Labels = &[(0x1, "low"), (0x2, "mid"), (0x3, "high")];

pub const PROFILE_COLOR_MODE: Labels = &[
    (0x1, "movie"),
    (0x2, "still"),
    (0x3, "s-cinetone"),
    (0x4, "cinema"),
    (0x5, "pro"),
    (0x6, "itu709-matrix"),
    (0x7, "black-and-white"),
    (0x8, "s-gamut3.cine"),
    (0x9, "s-gamut3"),
    (0xA, "bt.2020"),
    (0xB, "709"),
    (0xC, "s-gamut"),
    (0xD, "709tone"),
];

pub const PROFILE_DETAIL_BW_BALANCE: Labels = &[
    (0x1, "type1"),
    (0x2, "type2"),
    (0x3, "type3"),
    (0x4, "type4"),
    (0x5, "type5"),
];

pub const SHADING_COMPENSATION: Labels = &[(0x1, "off"), (0x2, "auto"), (0x3, "low")];

pub const CHROMATIC_COMPENSATION: Labels = &[(0x1, "off"), (0x2, "auto")];

pub const AF_S_PRIORITY: Labels = &[(0x1, "af"), (0x2, "release"), (0x3, "balanced-emphasis")];

pub const AF_APERTURE_DRIVE: Labels = &[
    (0x1, "standard"),
    (0x2, "focus-priority"),
    (0x3, "silent-priority"),
];

pub const MAGNIFIER_TIME: Labels = &[(0x2, "2s"), (0x5, "5s"), (0xFF, "no-limit")];

pub const SUBJECT_AF: Labels = &[(0x1, "off"), (0x2, "only"), (0x3, "priority")];

pub const ANIMAL_BIRD_PRIORITY: Labels = &[(0x1, "auto"), (0x2, "animal"), (0x3, "bird")];

pub const ANIMAL_BIRD_PARTS: Labels = &[
    (0x1, "eye+head+body"),
    (0x2, "eye+head"),
    (0x3, "eye"),
    (0xFF, "follow-individual-setting"),
];

pub const ANIMAL_PARTS: Labels = &[(0x1, "eye+head+body"), (0x2, "eye+head"), (0x3, "eye")];

pub const PROXY: Labels = &[(0x0, "rec-disable"), (0x1, "rec-enable")];

pub const PROXY_QUALITY: Labels = &[
    (0x1, "16m-420-10bit"),
    (0x2, "9m-420-10bit"),
    (0x3, "6m-420-8bit"),
    (0x4, "9m-420-8bit"),
];

pub const TIME_CODE_FORMAT: Labels = &[(0x1, "drop-frame"), (0x2, "non-drop-frame")];

pub const TIME_CODE_RUN: Labels = &[(0x1, "rec-run"), (0x2, "free-run")];

pub const TIME_CODE_MAKE: Labels = &[(0x1, "preset"), (0x2, "regenerate")];

pub const TIME_CODE_DISPLAY: Labels = &[
    (0x1, "counter"),
    (0x2, "time-code"),
    (0x3, "user-bit"),
    (0x4, "duration"),
];

pub const TOUCH: Labels = &[(0x1, "off"), (0x2, "on"), (0x3, "playback-only")];

pub const TOUCH_FUNCTION: Labels = &[
    (0x1, "off"),
    (0x2, "shutter"),
    (0x3, "focus"),
    (0x4, "tracking"),
    (0x5, "ae"),
    (0x6, "shutter+ae"),
    (0x7, "shutter+ae-off"),
    (0x8, "focus+ae"),
    (0x9, "focus+ae-off"),
    (0xA, "tracking+ae"),
    (0xB, "tracking+ae-off"),
];

pub const FINDER_MONITOR: Labels = &[
    (0x1, "auto"),
    (0x2, "viewfinder"),
    (0x3, "monitor"),
    (0x4, "auto-2"),
];

pub const SCREEN_DISPLAY: Labels = &[
    (0x1, "graphic"),
    (0x2, "all-info"),
    (0x3, "no-info"),
    (0x4, "histogram"),
    (0x5, "level"),
    (0x6, "for-viewfinder"),
    (0x7, "monitor-off"),
];

pub const DISPLAY_QUALITY: Labels = &[(0x1, "standard"), (0x2, "high")];

pub const LIVE_VIEW_EFFECT: Labels = &[(0x1, "on"), (0x2, "off")];

pub const GRID_LINE_TYPE: Labels = &[
    (0x1, "rule-of-thirds"),
    (0x2, "square"),
    (0x3, "diagonal+square"),
    (0x4, "golden-ratio"),
    (0x11, "custom-1"),
    (0x12, "custom-2"),
    (0x13, "custom-3"),
    (0x14, "custom-4"),
];

pub const MONITOR_BRIGHTNESS_MODE: Labels = &[(0x1, "manual"), (0x2, "sunny-weather")];

pub const GAMMA_ASSIST_TYPE: Labels = &[
    (0x1, "auto"),
    (0x302, "s-log2-to-709"),
    (0x303, "s-log3-to-709"),
    (0x401, "hlg-bt.2020"),
    (0x402, "hlg-709"),
];

pub const PLAYBACK_SLOT: Labels = &[(0x1, "slot-1"), (0x2, "slot-2")];

pub const AUDIO_SIGNALS: Labels = &[
    (0x1, "off"),
    (0x2, "on"),
    (0x3, "shutter-only"),
    (0x4, "all-but-shutter"),
];

pub const SAVE_TO: Labels = &[(0x1, "computer"), (0x10, "camera"), (0x11, "both")];
