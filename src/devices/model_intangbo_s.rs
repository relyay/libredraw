use crate::{driver::State, profiles::{NativePen, Profile, Sample}};
use crate::BG;
use crate::controls::Control::*;
use std::{fs, io, path::Path};
pub const PROFILE: Profile = Profile {
    key: "intangbo-s-f7",
    resolution: [100, 100],
    tilt: Some(90),
    eraser: false,
    report_size: 1101,
    artwork: Some(draw),
    controls: &[
        (Pad(1), "Ctrl+Z"),
        (Pad(2), "Ctrl+Shift+Z"),
        (Pad(3), "B"),
        (Pad(4), "E"),
        (Pad(5), "Space"),
        (Pad(6), crate::driver::OPEN_LIBREDRAW),
        (Pen(1), "RMB"),
        (Pen(2), "MMB"),
        (Clockwise(1), "RightBrace"),
        (Counterclockwise(1), "LeftBrace"),
        (Center(1), "Tab"),
    ],
    check_mode: Some(check_f7_mode),
    usb_id: crate::usb_profiles::F7_ID,
    product: "Intangbo S",
    interface: 2,
    native_pen: Some(NativePen {
        interface: 1,
        name_pattern: "*Parblo*Intangbo*S(F7)",
    }),
    axes: [17306, 10045, 8191],
    init: &[&[2, 176, 4, 0, 0, 0, 0, 0]],
    decode: decode_f7,
};
// Interface 2 carries vendor reports. The coordinate mode is advertised
// on interface 1 of the same physical USB device, even before pen motion.
fn check_f7_mode(hid: &Path) -> io::Result<()> {
    let usb = hid.join("../..").canonicalize()?;
    for entry in fs::read_dir("/sys/class/hidraw")?.flatten() {
        let sibling = entry.path().join("device");
        if sibling.join("../..").canonicalize().ok().as_ref() != Some(&usb) {
            continue;
        }
        let info = fs::read_to_string(sibling.join("uevent")).unwrap_or_default();
        if info
            .lines()
            .any(|l| l.starts_with("HID_PHYS=") && l.ends_with("/input1"))
        {
            let desc = fs::read(sibling.join("report_descriptor"))?;
            return check_pen_descriptor(&desc);
        }
    }
    Err(io::Error::other("Waiting for the USB pen interface"))
}
fn check_pen_descriptor(desc: &[u8]) -> io::Result<()> {
    // HID Logical Maximum X, Input, Usage Y, Physical Maximum Y, Logical Maximum Y.
    for d in desc.windows(13) {
        if d[0] == 0x26 && d[3..8] == [0x81, 2, 9, 0x31, 0x46] && d[10] == 0x26 {
            return match (
                u16::from_le_bytes([d[1], d[2]]),
                u16::from_le_bytes([d[11], d[12]]),
            ) {
                (24000, 10800) => Err(io::Error::other("Reconnect your tablet via USB")),
                (17306, 10045) => Ok(()),
                _ => Err(io::Error::other("Unknown F7 coordinate range")),
            };
        }
    }
    Err(io::Error::other("Missing F7 coordinate range"))
}

fn decode_f7(s: &mut State, p: &Profile, b: &[u8]) -> bool {
    if b.len() != 10 || b[0] != 2 {
        return false;
    }
    match b[1] {
        0xf0 => match (b[2], b[3]) {
            (8, 1) => s.press(Clockwise(1), true),
            (8, 2) => s.press(Counterclockwise(1), true),
            (8, 3) => s.press(Center(1), true),
            (keys, 0) => {
                s.press(Center(1), false);
                for i in 0..6 {
                    s.press(Pad(i + 1), keys & (1 << i) != 0)
                }
            }
            _ => return false,
        },
        0xc0 => s.leave(),
        0xa0..=0xa7 => {
            let word = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]) as i32;
            s.pen(
                p,
                Sample {
                    xy: [word(2), word(4)],
                    pressure: (b[1] & 1 != 0).then(|| word(6)),
                    tilt: [b[8] as i8 as i32, b[9] as i8 as i32],
                    eraser: false,
                },
            );
            s.press(Pen(1), b[1] & 2 != 0);
            s.press(Pen(2), b[1] & 4 != 0);
        }
        _ => return false,
    }
    true
}
#[test]
fn detect_f7_frames() {
    assert!(
        check_pen_descriptor(&[
            0x26, 0xc0, 0x5d, 0x81, 2, 9, 0x31, 0x46, 0x49, 0x0c, 0x26, 0x30, 0x2a
        ])
        .is_err()
    );
    check_pen_descriptor(&[
        0x26, 0x9a, 0x43, 0x81, 2, 9, 0x31, 0x46, 0x6e, 0x28, 0x26, 0x3d, 0x27,
    ])
    .unwrap();
    assert!(check_pen_descriptor(&[]).is_err());
}

#[test]
fn identify_connected_model() {
    let info = "HID_ID=0003:00000483:0000A014\nHID_NAME=  Parblo Intangbo  S(F7)\nHID_PHYS=usb-0000:03:00.4-2/input2";
    let profile = &PROFILE;
    assert_eq!(
        profile.matched_model(info).as_deref(),
        Some("Parblo Intangbo S(F7)")
    );
    assert!(
        profile
            .matched_model(&info.replace("input2", "input1"))
            .is_none()
    );
    assert!(
        profile
            .matched_model(&info.replace("Intangbo", "Other"))
            .is_none()
    );
}

#[cfg(test)]
use crate::test_app;
use crate::{App, FAINT, INK, artwork::scale};
use eframe::egui::*;
fn draw(ui: &mut Ui, app: &mut App, s: &State, r: Rect) {
    let z = scale(r);
    // The tablet starts at y = 15 in drawing coordinates.
    let o = r.center_top() - vec2(285.5, 15.) * z;
    let at = |x, y| o + vec2(x, y) * z;
    let rect = |x, y, w, h| Rect::from_min_size(at(x, y), vec2(w, h) * z);
    let p = ui.painter().clone();
    let gray = Color32::from_gray;
    let line = |a, b, w: f32, col| {
        p.line_segment([a, b], Stroke::new(w * z, col));
    };
    let text = |x, y, t: &str, size: f32, c| {
        p.text(
            at(x, y),
            Align2::CENTER_CENTER,
            t,
            FontId::proportional(size * z),
            c,
        );
    };
    let body = rect(95., 15., 536., 348.);
    for n in (1..=12).rev() {
        p.rect_filled(
            body.translate(vec2(0., 9.)).expand(n as f32),
            21,
            Color32::from_black_alpha(9),
        );
    }
    p.rect_filled(body.translate(vec2(0., 5.)), 21, gray(8));
    p.rect_filled(body, 21, gray(48));
    p.rect_stroke(
        body,
        21,
        Stroke::new(1.3 * z, gray(105)),
        StrokeKind::Inside,
    );
    line(at(185., 17.), at(185., 361.), 1., gray(25));
    let active = Rect::from_center_size(at(408., 189.), vec2(401., 233.) * z);
    p.rect_filled(active, 4, gray(41));
    for i in 0..=16 {
        for j in 0..=9 {
            p.circle_filled(
                active.min + active.size() * vec2(i as f32 / 16., j as f32 / 9.),
                0.9 * z,
                gray(82),
            );
        }
    }
    for x in [0., 1.] {
        for y in [0., 1.] {
            let v = active.min + active.size() * vec2(x, y);
            line(v, v + vec2(12. * (1. - 2. * x) * z, 0.), 1.5, FAINT);
            line(v, v + vec2(0., 12. * (1. - 2. * y) * z), 1.5, FAINT);
        }
    }

    if s.near && app.c.show_pen_position {
        p.circle_filled(
            active.min + active.size() * vec2(s.raw[0], s.raw[1]),
            4. * z,
            INK,
        );
    }
    draw_pen(&p, at(0., 410.), z);

    let lang = app.c.language;
    let mut key = |i: usize, b: Rect, t: &str, round: u8| {
        let res = ui
            .interact(
                if i == 8 { b.expand(8. * z) } else { b },
                ui.id().with((i, b.min.x.to_bits())),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let res = if app.c.show_tooltips {
            res.on_hover_text(if i == 8 {
                lang.text("Dial").into()
            } else {
                format!(
                    "{}   ·   {}",
                    PROFILE.controls[i].0.label(lang),
                    lang.shortcut(&app.c.actions[i])
                )
            })
        } else {
            res
        };
        if res.clicked() && app.tab == 0 {
            app.sel = i;
            app.tab = 0
        }
        let selected = app.tab == 0 && app.sel == i;
        let fill = if s.pressed.iter().any(|&c| {
            if i == 8 {
                c.dial() == Some(1)
            } else {
                c == PROFILE.controls[i].0
            }
        }) || selected
        {
            INK
        } else if res.hovered() {
            gray(85)
        } else {
            gray(27)
        };
        p.rect_filled(b, round, fill);
        p.rect_stroke(
            b,
            round,
            Stroke::new(1. * z, if selected { INK } else { gray(93) }),
            StrokeKind::Inside,
        );
        let font = FontId::proportional(14. * z);
        let width = p.layout_no_wrap(t.into(), font.clone(), INK).size().x;
        let scale = ((b.width() - 10. * z) / width).min(1.);
        p.text(
            b.center(),
            Align2::CENTER_CENTER,
            t,
            FontId::proportional(font.size * scale),
            if fill == INK { BG } else { gray(225) },
        );
    };
    for (i, dy) in [-129., -94., -59., 59., 94., 129.].into_iter().enumerate() {
        let y = 189. + dy;
        key(i, rect(116., y - 14.5, 48., 29.), &(i + 1).to_string(), 8);
        line(at(85., y), at(113., y), 1., FAINT);
        key(
            i,
            rect(-60., y - 13., 143., 26.),
            &lang.shortcut(&app.c.actions[i]),
            7,
        );
    }
    let center = at(140., 189.);
    p.circle_filled(center, 38. * z, gray(17));
    for n in 0..56 {
        let v = Vec2::angled(n as f32 * std::f32::consts::TAU / 56.) * z;
        line(center + v * 32., center + v * 36., 1.2, gray(119));
    }
    key(8, rect(110., 159., 60., 60.), "↻", 60);
    for (i, x) in [(6, 268.), (7, 321.)] {
        key(
            i,
            rect(x, 399., 52., 22.),
            if i == 6 { "1" } else { "2" },
            7,
        );
        let tx = if i == 6 { 235. } else { 406. };
        line(at(x + 26., 425.), at(tx, 438.), 1., FAINT);
        text(
            tx,
            450.,
            &short(&lang.shortcut(&app.c.actions[i]), 16),
            12.,
            FAINT,
        );
    }
}
fn draw_pen(p: &Painter, origin: Pos2, scale: f32) {
    let at = |x, y| origin + vec2(x, y) * scale;
    // Each cross section gives the shaft position, radius and surface brightness.
    // Interpolate the highlights along the taper and around the end cap.
    let mut mesh = Mesh::default();
    let shades = [
        (-1., 0.62),
        (-0.82, 1.1),
        (-0.55, 1.35),
        (-0.1, 1.),
        (0.72, 0.57),
        (1., 0.34),
    ];
    let stride = shades.len() as u32;
    for (x, radius, value) in [
        (158., 0., 175.),
        (159.5, 2., 195.),
        (164., 2.4, 154.),
        (164., 4., 62.),
        (193., 11., 78.),
        (209., 14., 63.),
        (210., 14., 24.),
        (212., 14., 24.),
        (213., 15., 69.),
        (228., 17., 65.),
        (249., 17., 64.),
        (277., 16., 62.),
        (385., 16., 57.),
        (399., 15., 54.),
        (400., 15., 22.),
        (402., 15., 22.),
        (403., 15., 81.),
        (405., 15., 62.),
        (548., 12., 56.),
        (549., 12., 22.),
        (550., 12., 155.),
        (554., 12., 157.),
        (555., 12., 28.),
        (556., 12., 59.),
        (568., 12., 57.),
        (574., 10.4, 54.),
        (578.4, 6., 49.),
        (580., 0., 43.),
    ] {
        let start = mesh.vertices.len() as u32;
        for (dy, light) in shades {
            mesh.colored_vertex(
                at(x, dy * radius),
                Color32::from_gray((value * light) as u8),
            );
        }
        if start > 0 {
            for i in start..start + stride - 1 {
                mesh.add_triangle(i - stride, i, i + 1);
                mesh.add_triangle(i - stride, i + 1, i + 1 - stride);
            }
        }
    }
    p.add(mesh);
    let recess = Rect::from_center_size(at(320.5, 0.), vec2(111., 25.) * scale);
    p.rect_filled(recess, 10, Color32::from_gray(15));
}

fn short(t: &str, n: usize) -> String {
    if t.chars().count() <= n {
        t.to_owned()
    } else {
        format!("{}…", t.chars().take(n - 1).collect::<String>())
    }
}
#[test]
fn interactive_controls() {
    let ctx = Context::default();
    let mut app = test_app(&ctx);
    app.sel = 99;
    let mut frame = |events: Vec<Event>| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(710., 470.))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                crate::artwork::draw(ui, &mut app, &State::default())
            });
        });
        app.sel
    };
    frame(vec![]);
    for (i, (x, y)) in [
        (140., 60.),
        (-40., 95.),
        (140., 130.),
        (140., 247.),
        (140., 282.),
        (140., 317.),
        (294., 410.),
        (347., 410.),
        (165., 189.),
        (115., 189.),
        (140., 189.),
    ]
    .into_iter()
    .enumerate()
    {
        let pos = pos2(x + 69.5, y - 15.);
        let click = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![Event::PointerMoved(pos), click(true)]);
        assert_eq!(frame(vec![click(false)]), i.min(8));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::MODES;
    #[test]
    fn dial() {
        for (v, key) in [
            (0, Pad(4)),
            (1, Clockwise(1)),
            (2, Counterclockwise(1)),
            (3, Center(1)),
        ] {
            let mut s = State::default();
            assert!(
                s.report(&PROFILE, &[2, 240, 8, v, 0, 0, 0, 0, 0, 0])
                    .is_some()
            );
            assert_eq!(s.pressed, [key]);
            assert_eq!(s.release_pulses(), key.pulse());
            s.report(&PROFILE, &[2, 240, 0, 0, 0, 0, 0, 0, 0, 0]);
            assert!(s.pressed.is_empty());
        }
    }
    #[test]
    fn whole_wheel() {
        let mut s = State::default();
        for _ in 0..2 {
            s.report(&PROFILE, &[2, 240, 8, 3, 0, 0, 0, 0, 0, 0]);
        }
        assert_eq!(s.modes.get(&1), Some(&1));
        assert_eq!(s.binding(&PROFILE, Clockwise(1)), "Ctrl+Equal");
        for i in 0..MODES.len() {
            let d = PROFILE.dial(1);
            d.set_preset(&mut s.cfg, i);
            assert_eq!(d.preset(&s.cfg), Some(i));
        }
    }
    #[test]
    fn pressure() {
        let mut s = State::default();
        s.report(&PROFILE, &[2, 161, 173, 18, 202, 25, 20, 0, 7, 236]);
        assert_eq!(s.pos, [4781, 6602, 20, 7, -20]);
        s.report(&PROFILE, &[2, 162, 68, 21, 217, 29, 0, 0, 28, 8]);
        assert_eq!(s.pressed, [Pen(1)]);
        s.report(&PROFILE, &[2, 164, 28, 21, 19, 29, 0, 0, 17, 0]);
        assert_eq!(s.pressed, [Pen(2)]);
        s.report(&PROFILE, &[2, 192, 98, 17, 5, 26, 0, 0, 0, 0]);
        assert!(!s.near);
        assert!(s.pressed.is_empty());
    }
    #[test]
    fn open_libredraw_on_press_only() {
        let mut s = State::default();
        for (buttons, expected) in [(32, true), (32, false), (33, false), (0, false), (32, true)] {
            assert_eq!(
                s.report(&PROFILE, &[2, 240, buttons, 0, 0, 0, 0, 0, 0, 0]),
                Some(expected)
            );
        }
        s.cfg.actions.swap(0, 5);
        for (buttons, expected) in [(0, false), (32, false), (1, true)] {
            assert_eq!(
                s.report(&PROFILE, &[2, 240, buttons, 0, 0, 0, 0, 0, 0, 0]),
                Some(expected)
            );
        }
    }
}
