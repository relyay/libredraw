pub use crate::devices::{LEGACY, PROFILES};
use crate::{
    controls::Control,
    driver::{Config, State},
    usb_profiles::WINDOWS_REQUESTS,
};
use std::{io, path::Path};
#[derive(Clone, Copy)]
pub struct NativePen {
    pub interface: u8,
    pub name_pattern: &'static str,
}

#[derive(Clone, Copy)]
pub struct Profile {
    pub key: &'static str,
    pub controls: &'static [(Control, &'static str)],
    pub resolution: [i32; 2],
    pub tilt: Option<i32>,
    pub eraser: bool,
    pub report_size: usize,
    pub artwork: Option<fn(&mut eframe::egui::Ui, &mut crate::App, &State, eframe::egui::Rect)>,
    pub check_mode: Option<fn(&Path) -> io::Result<()>>,
    pub usb_id: (u16, u16),
    pub product: &'static str,
    pub interface: u8,
    pub native_pen: Option<NativePen>,
    pub axes: [i32; 3],
    pub init: &'static [&'static [u8]],
    pub decode: fn(&mut State, &Profile, &[u8]) -> bool,
}
impl Profile {
    pub fn matched_model(&self, info: &str) -> Option<String> {
        let field = |key| info.lines().find_map(|line| line.strip_prefix(key));
        let (vendor, product) = self.usb_id;
        if field("HID_ID=")? != format!("0003:{vendor:08X}:{product:08X}")
            || !field("HID_PHYS=")?.ends_with(&format!("/input{}", self.interface))
        {
            return None;
        }
        let model = field("HID_NAME=")?
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        model.contains(self.product).then_some(model)
    }
}

// A more specific revision wins when models share the same USB identifiers.
pub fn identify<'a>(profiles: &'a [Profile], info: &str) -> Option<(&'a Profile, String)> {
    profiles
        .iter()
        .filter_map(|p| p.matched_model(info).map(|name| (p, name)))
        .max_by_key(|(p, _)| p.product.len())
}

pub struct Sample {
    pub xy: [i32; 2],
    pub pressure: Option<i32>,
    pub tilt: [i32; 2],
    pub eraser: bool,
}
impl State {
    pub fn pen(&mut self, p: &Profile, sample: Sample) {
        self.near = true;
        self.eraser = p.eraser && sample.eraser;
        self.raw = std::array::from_fn(|i| sample.xy[i] as f32 / p.axes[i] as f32);
        self.pos = transform(&sample, &self.cfg, p.axes, p.tilt.unwrap_or(0));
        self.peak = self.peak.max(self.pos[2]);
    }
    pub fn leave(&mut self) {
        self.near = false;
        self.eraser = false;
        self.pressed.retain(|c| !matches!(c, Control::Pen(_)));
        self.pos[2..].fill(0);
    }
}
fn transform(b: &Sample, c: &Config, axes: [i32; 3], limit: i32) -> [i32; 5] {
    let coord = |i: usize, scale: f32| {
        let max = axes[i] as f32;
        let v = ((b.xy[i] as f32 - max * (1. - scale) * c.offset[i]) / scale).clamp(0., max);
        (if c.flip { max - v } else { v }).round() as i32
    };
    let tilt = |v: i32| v.clamp(-limit, limit) * if c.flip { -1 } else { 1 };
    let max = axes[2] as f32;
    let pressure = b.pressure.map_or(0, |v| {
        ((v as f32 / max).clamp(0., 1.).powf(c.gamma) * max)
            .round()
            .clamp(1., max) as i32
    });
    [
        coord(0, c.width),
        coord(1, c.height),
        pressure,
        tilt(b.tilt[0]),
        tilt(b.tilt[1]),
    ]
}
pub fn write_udev_rules(profiles: &[Profile], mut out: impl io::Write) -> io::Result<()> {
    for profile in profiles {
        let (vendor, product) = profile.usb_id;
        if WINDOWS_REQUESTS
            .iter()
            .any(|mode| mode.id == profile.usb_id)
        {
            writeln!(
                out,
                r#"ACTION=="add", SUBSYSTEM=="usb", ENV{{DEVTYPE}}=="usb_device", ATTR{{idVendor}}=="{vendor:04x}", ATTR{{idProduct}}=="{product:04x}", TAG+="systemd", ENV{{SYSTEMD_WANTS}}+="libredraw-usb.service""#
            )?;
        }
        let ids =
            format!(r#"ENV{{ID_VENDOR_ID}}=="{vendor:04x}", ENV{{ID_MODEL_ID}}=="{product:04x}""#);
        writeln!(
            out,
            r#"SUBSYSTEM=="hidraw", {ids}, ENV{{ID_USB_INTERFACE_NUM}}=="{:02x}", TAG+="uaccess""#,
            profile.interface
        )?;
        if let Some(pen) = &profile.native_pen {
            writeln!(
                out,
                r#"SUBSYSTEM=="input", KERNEL=="event*", ENV{{ID_INPUT_TABLET}}=="1", {ids}, ENV{{ID_USB_INTERFACE_NUM}}=="{:02x}", ATTRS{{name}}=="{}", TEST!="/etc/libredraw/keep-native-pen", ENV{{LIBINPUT_IGNORE_DEVICE}}="1""#,
                pen.interface, pen.name_pattern
            )?;
        }
    }
    Ok(())
}

#[test]
fn offset_and_flip() {
    let mut c = Config {
        width: 0.5,
        height: 0.5,
        offset: [1., 0.],
        ..Config::default()
    };
    let b = Sample {
        xy: [750, 250],
        pressure: None,
        tilt: [0; 2],
        eraser: false,
    };
    assert_eq!(transform(&b, &c, [1000, 1000, 8191], 90)[..2], [500, 500]);
    c.flip = true;
    c.offset = [0., 0.];
    assert_eq!(transform(&b, &c, [1000, 1000, 8191], 90)[..2], [0, 500]);
}
#[test]
fn udev_rules_follow_each_profile_and_allow_native_input() {
    let second = Profile {
        usb_id: (0x12ab, 0x0034),
        interface: 3,
        native_pen: Some(NativePen {
            interface: 0,
            name_pattern: "Example Pen",
        }),
        ..LEGACY
    };
    let third = Profile {
        usb_id: (0x1234, 0x5678),
        native_pen: None,
        ..LEGACY
    };
    let mut rules = Vec::new();
    write_udev_rules(&[second, third], &mut rules).unwrap();
    let rules = String::from_utf8(rules).unwrap();
    let lines: Vec<_> = rules.lines().collect();
    assert_eq!(lines.len(), 3);
    assert!(lines[0].contains(r#"ENV{ID_USB_INTERFACE_NUM}=="03", TAG+="uaccess""#));
    assert!(lines[1].contains(r#"ENV{ID_VENDOR_ID}=="12ab", ENV{ID_MODEL_ID}=="0034", ENV{ID_USB_INTERFACE_NUM}=="00", ATTRS{name}=="Example Pen""#));
    assert!(lines[1].contains(r#"ENV{ID_INPUT_TABLET}=="1""#));
    assert!(
        lines[1]
            .contains(r#"TEST!="/etc/libredraw/keep-native-pen", ENV{LIBINPUT_IGNORE_DEVICE}="1""#)
    );
    assert!(lines[2].contains(r#"ENV{ID_MODEL_ID}=="5678""#));
    assert!(!lines[2].contains("LIBINPUT_IGNORE_DEVICE"));
}

// Fail during packaging rather than shipping a partial or ambiguous layout.
pub fn validate() -> io::Result<()> {
    for (i, p) in PROFILES.iter().enumerate() {
        let invalid = || io::Error::other(format!("Invalid profile: {}", p.key));
        if p.key.is_empty()
            || p.product.is_empty()
            || p.report_size == 0
            || p.axes.iter().chain(&p.resolution).any(|&v| v <= 0)
            || p.tilt.is_some_and(|t| t <= 0)
            || PROFILES[..i].iter().any(|q| {
                q.key == p.key
                    || (q.usb_id == p.usb_id
                        && q.interface == p.interface
                        && q.product == p.product)
            })
        {
            return Err(invalid());
        }
        for (index, &(c, default)) in p.controls.iter().enumerate() {
            if !c.valid(default) || p.index(c) != Some(index) {
                return Err(invalid());
            }
            if let Some(n) = c.dial()
                && (p.index(Control::Clockwise(n)).is_none()
                    || p.index(Control::Counterclockwise(n)).is_none())
            {
                return Err(invalid());
            }
        }
    }
    for mode in WINDOWS_REQUESTS {
        if mode.mobile_descriptor.is_empty()
            || mode.product.is_empty()
            || !PROFILES
                .iter()
                .any(|p| p.usb_id == mode.id && mode.product.contains(p.product))
        {
            return Err(io::Error::other(
                "USB mode without a matching tablet profile",
            ));
        }
    }
    Ok(())
}

#[test]
fn registered_defaults_and_controls_are_valid() {
    validate().unwrap()
}

#[cfg(test)]
pub(crate) mod fixture {
    use super::*;
    use Control::*;
    // Synthetic profile only. Never exposed to discovery or udev.
    pub static TABLET: Profile = Profile {
        key: "fixture",
        product: "Example",
        usb_id: (0x1234, 0xabcd),
        interface: 0,
        axes: [2000, 1000, 1023],
        resolution: [20, 20],
        tilt: None,
        eraser: true,
        report_size: 2,
        init: &[],
        check_mode: None,
        native_pen: None,
        artwork: None,
        controls: &[
            (Pad(1), "B"),
            (Pad(2), "E"),
            (Pad(3), "—"),
            (Pad(4), "—"),
            (Pad(5), "—"),
            (Pad(6), "—"),
            (Pad(7), "—"),
            (Pad(8), "—"),
            (Pad(9), "—"),
            (Pad(10), "—"),
            (Pad(11), "—"),
            (Pad(12), "—"),
            (Pad(13), "—"),
            (Pad(14), "—"),
            (Pad(15), "—"),
            (Pad(16), "—"),
            (Pad(17), "—"),
            (Pad(18), "Ctrl+Z"),
            (Pen(1), "MMB"),
        ],
        decode: |s, p, b| {
            let [key, down] = *b else { return false };
            s.press(Pad(key.into()), down != 0);
            s.pen(
                p,
                Sample {
                    xy: [1000, 500],
                    pressure: Some(1023),
                    tilt: [20, -5],
                    eraser: true,
                },
            );
            true
        },
    };
    #[test]
    fn large_layout_and_optional_features() {
        let p = &TABLET;
        let mut state = State {
            cfg: Config::for_profile(p),
            ..Default::default()
        };
        state.report(p, &[18, 1]);
        assert_eq!(state.pressed, [Pad(18)]);
        assert_eq!(state.binding(p, Pad(18)), "Ctrl+Z");
        assert_eq!(state.pos, [1000, 500, 1023, 0, 0]);
        assert!(state.eraser);
        state.report(p, &[18, 0]);
        assert!(state.pressed.is_empty());
        let mut rules = vec![];
        write_udev_rules(&[TABLET], &mut rules).unwrap();
        let rules = String::from_utf8(rules).unwrap();
        assert_eq!(rules.lines().count(), 1);
        assert!(rules.contains("hidraw"));
    }
    #[test]
    fn dials_are_independent() {
        let p = &Profile {
            controls: &[
                (Center(2), "Tab"),
                (Clockwise(1), "6"),
                (Counterclockwise(2), "LeftBrace"),
                (Clockwise(2), "RightBrace"),
                (Counterclockwise(1), "4"),
            ],
            decode: |s, _, b| {
                s.press(Center(2), b[0] != 0);
                true
            },
            ..TABLET
        };
        let mut s = State {
            cfg: Config::for_profile(p),
            ..Default::default()
        };
        s.report(p, &[1]);
        assert_eq!(s.binding(p, Clockwise(1)), "6");
        assert_eq!(s.binding(p, Clockwise(2)), "Ctrl+Equal");
        assert_eq!(s.binding(p, Counterclockwise(2)), "Ctrl+Minus");
        assert!(p.dial(1).center.is_none());
    }
}

#[test]
fn revision_specific_profile_wins_regardless_of_order() {
    let base = fixture::TABLET;
    let pro = Profile {
        key: "pro",
        product: "Example Pro",
        ..base
    };
    let info = "HID_ID=0003:00001234:0000ABCD\nHID_NAME=Example Pro\nHID_PHYS=usb-test/input0";
    for profiles in [[base, pro], [pro, base]] {
        assert_eq!(identify(&profiles, info).unwrap().0.key, "pro");
    }
}
