use crate::profiles::{PROFILES, Profile};
use crate::{controls::Control, profiles::LEGACY};
use evdev::{
    AbsInfo, AbsoluteAxisCode, AttributeSet, InputEvent, KeyCode, UinputAbsSetup,
    uinput::VirtualDevice,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use std::{
    fs,
    io::{self, Read, Write},
    process::Command,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum Language {
    Russian,
    English,
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub language: Language,
    pub show_tooltips: bool,
    pub show_pen_position: bool,
    pub show_grid: bool,
    pub pressure_percent: bool,
    pub actions: Vec<String>,
    pub gamma: f32,
    pub flip: bool,
    pub width: f32,
    pub height: f32,
    // Relative position within the remaining travel, centered for old configurations.
    pub offset: [f32; 2],
    pub cycle: bool,
    pub extra_cycles: BTreeMap<usize, bool>,
}
pub const OPEN_LIBREDRAW: &str = "LibreDraw";

impl Default for Config {
    fn default() -> Self {
        Self {
            language: Language::system(),
            show_tooltips: true,
            show_pen_position: true,
            show_grid: true,
            pressure_percent: false,
            actions: LEGACY.controls.iter().map(|(_, a)| (*a).into()).collect(),
            extra_cycles: Default::default(),
            gamma: 1.,
            flip: false,
            width: 1.,
            height: 1.,
            offset: [0.5; 2],
            cycle: true,
        }
    }
}
#[derive(Default, Serialize, Deserialize, Clone)]
pub struct State {
    pub raw: [f32; 2],
    pub axes: [i32; 3],
    pub profile: String,
    pub modes: BTreeMap<usize, usize>,
    pub eraser: bool,
    pub cfg: Config,
    pub status: String,
    pub pos: [i32; 5],
    pub pressed: Vec<Control>,
    pub near: bool,
    pub peak: i32,
}

type Tablet = Arc<Mutex<State>>;
pub type Shared = Arc<Mutex<BTreeMap<PathBuf, Tablet>>>;

pub fn snapshot_all(shared: &Shared) -> BTreeMap<PathBuf, State> {
    let tablets = shared.lock().unwrap().clone();
    tablets
        .into_iter()
        .map(|(path, state)| (path, state.lock().unwrap().clone()))
        .collect()
}
pub fn chord(s: &str) -> Option<Vec<u16>> {
    if s == "—" {
        return Some(vec![]);
    }
    Language::English
        .shortcut(s)
        .split('+')
        .map(|s| match s.trim().to_uppercase().as_str() {
            "RMB" => Some(331),
            "MMB" => Some(332),
            "CTRL" => Some(29),
            "SHIFT" => Some(42),
            "ALT" => Some(56),
            k => format!("KEY_{k}")
                .parse::<KeyCode>()
                .ok()
                .map(|k| k.0)
                .filter(|k| matches!(*k,1..=83|86..=88|96..=100|102..=111|125..=126)),
        })
        .collect()
}
fn pen_name(model: &str) -> String {
    const SUFFIX: &str = " (LibreDraw)";
    // evdev requires two spare bytes in the 80-byte uinput name buffer.
    const MAX_MODEL_BYTES: usize = 80 - 2 - SUFFIX.len();
    // Omit an attached hardware revision such as "S(F7)" in the desktop label.
    let model = match model.rsplit_once('(') {
        Some((base, tail)) if !base.is_empty() && !base.ends_with(' ') && tail.ends_with(')') => {
            base
        }
        _ => model,
    };
    let short = &model[..model.floor_char_boundary(MAX_MODEL_BYTES)];
    format!("{}{SUFFIX}", short.trim_end())
}

fn devices(profile: &Profile, model: &str) -> io::Result<(VirtualDevice, VirtualDevice)> {
    let mut keys = AttributeSet::new();
    for k in [320, 330] {
        keys.insert(KeyCode(k))
    }
    if profile
        .controls
        .iter()
        .any(|(c, _)| matches!(c, Control::Pen(_)))
    {
        keys.insert(KeyCode(331));
        keys.insert(KeyCode(332));
    }
    if profile.eraser {
        keys.insert(KeyCode(321))
    }
    let name = pen_name(model);
    let mut pen = VirtualDevice::builder()?.name(&name).with_keys(&keys)?;
    for (axis, min, max, res) in axes(profile) {
        pen = pen.with_absolute_axis(&UinputAbsSetup::new(
            AbsoluteAxisCode(axis),
            AbsInfo::new(0, min, max, 0, 0, res),
        ))?;
    }
    let mut keys = AttributeSet::new();
    for k in (1..=83)
        .chain(86..=88)
        .chain(96..=100)
        .chain(102..=111)
        .chain(125..=126)
    {
        keys.insert(KeyCode(k))
    }
    Ok((
        pen.build()?,
        VirtualDevice::builder()?
            .name("LibreDraw Express Keys")
            .with_keys(&keys)?
            .build()?,
    ))
}

fn axes(profile: &Profile) -> Vec<(u16, i32, i32, i32)> {
    let mut axes = vec![
        (0, 0, profile.axes[0], profile.resolution[0]),
        (1, 0, profile.axes[1], profile.resolution[1]),
        (24, 0, profile.axes[2], 0),
    ];
    if let Some(t) = profile.tilt {
        axes.extend([(26, -t, t, 1), (27, -t, t, 1)])
    }
    axes
}
pub const MODES: [(&str, &str, &str); 5] = [
    ("Brush size", "RightBrace", "LeftBrace"),
    ("Zoom", "Ctrl+Equal", "Ctrl+Minus"),
    ("Canvas rotation", "6", "4"),
    ("Switch tabs", "Ctrl+Tab", "Ctrl+Shift+Tab"),
    ("Disabled", "—", "—"),
];
struct Output {
    pen: VirtualDevice,
    kb: VirtualDevice,
    held: Vec<u16>,
}
impl Output {
    fn emit(&mut self, s: &State, p: &Profile) -> io::Result<()> {
        let mut next = vec![];

        for &c in &s.pressed {
            for k in chord(s.binding(p, c)).unwrap_or_default() {
                if !next.contains(&k) {
                    next.push(k)
                }
            }
        }
        let key = |k, v| InputEvent::new(1, k, v);
        let mut pen = vec![key(320, (s.near && !s.eraser) as i32)];
        if p.eraser {
            pen.push(key(321, (s.near && s.eraser) as i32))
        }
        if s.near {
            let count = if p.tilt.is_some() { 5 } else { 3 };
            for (k, v) in [0, 1, 24, 26, 27].into_iter().zip(s.pos).take(count) {
                pen.push(InputEvent::new(3, k, v))
            }
        } else {
            pen.push(InputEvent::new(3, 24, 0))
        }
        pen.push(key(330, (s.pos[2] > 0) as i32));
        if p.controls.iter().any(|(c, _)| matches!(c, Control::Pen(_))) {
            for k in [331, 332] {
                pen.push(key(k, (s.near && next.contains(&k)) as i32))
            }
        }
        let mut kb = vec![];
        for &k in self.held.iter().rev() {
            if k < 256 && !next.contains(&k) {
                kb.push(key(k, 0))
            }
        }
        for &k in &next {
            if k < 256 && !self.held.contains(&k) {
                kb.push(key(k, 1))
            }
        }
        if !kb.is_empty() {
            self.kb.emit(&kb)?
        }
        self.held = next;
        self.pen.emit(&pen)
    }
}

fn session(
    tablet: &Tablet,
    path: &Path,
    device: &Path,
    profile: &Profile,
    model: &str,
) -> io::Result<()> {
    if let Some(check) = profile.check_mode {
        check(device)?
    }
    let mut file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(|e| io::Error::other(format!("{} • {e}", path.display())))?;
    let (pen, kb) =
        devices(profile, model).map_err(|e| io::Error::other(format!("uinput • {e}")))?;
    let mut out = Output {
        pen,
        kb,
        held: vec![],
    };

    for report in profile.init {
        file.write_all(report)?
    }
    {
        let mut s = tablet.lock().unwrap();
        s.axes = profile.axes;
        s.status = format!("USB · {model}");
    }
    let mut data = vec![0; profile.report_size];
    loop {
        let n = file.read(&mut data)?;
        if n == 0 {
            return Err(io::Error::other("USB disconnected"));
        }
        let open = {
            let mut s = tablet.lock().unwrap();
            let Some(open) = s.report(profile, &data[..n]) else {
                continue;
            };
            out.emit(&s, profile)?;
            if s.release_pulses() {
                out.emit(&s, profile)?
            }
            open
        };
        if open {
            thread::spawn(|| {
                if let Err(e) = std::env::current_exe().and_then(|exe| Command::new(exe).status()) {
                    eprintln!("LibreDraw: {e}");
                }
            });
        }
    }
}

impl State {
    fn configure(&mut self, c: Config, p: &Profile) {
        if c.gamma != self.cfg.gamma {
            self.peak = 0
        }
        self.modes.retain(|&n, _| {
            let d = p.dial(n);
            self.cfg.cycling(n) == c.cycling(n)
                && self.cfg.actions[d.cw] == c.actions[d.cw]
                && self.cfg.actions[d.ccw] == c.actions[d.ccw]
        });
        self.cfg = c;
    }
}

pub fn run(shared: Shared, settings: PathBuf) {
    // Each hidraw reader can block independently. Retry failed sessions without
    // starving other tablets, even when they use the same profile.
    let mut workers: BTreeMap<PathBuf, thread::JoinHandle<()>> = BTreeMap::new();
    let mut stamp = None;
    let mut scan = 0;
    loop {
        let now = fs::metadata(&settings).and_then(|m| m.modified()).ok();
        if now != stamp {
            let tablets = shared.lock().unwrap().clone();
            for tablet in tablets.values() {
                let key = tablet.lock().unwrap().profile.clone();
                if let Some(p) = PROFILES.iter().find(|p| p.key == key)
                    && let Some(c) = Config::load(&settings, p)
                {
                    tablet.lock().unwrap().configure(c, p);
                }
            }
            stamp = now;
        }
        if scan == 0 {
            workers.retain(|_, w| !w.is_finished());

            if let Ok(entries) = fs::read_dir("/sys/class/hidraw") {
                for entry in entries.flatten() {
                    let path = Path::new("/dev").join(entry.file_name());
                    if workers.contains_key(&path) {
                        continue;
                    }
                    let device = entry.path().join("device");
                    let info = fs::read_to_string(device.join("uevent")).unwrap_or_default();
                    let Some((profile, model)) = crate::profiles::identify(PROFILES, &info) else {
                        continue;
                    };
                    let tablet = Arc::new(Mutex::new(State {
                        profile: profile.key.into(),
                        cfg: Config::load(&settings, profile)
                            .unwrap_or_else(|| Config::for_profile(profile)),
                        status: model.clone(),
                        ..Default::default()
                    }));
                    shared.lock().unwrap().insert(path.clone(), tablet.clone());
                    workers.insert(
                        path.clone(),
                        thread::spawn(move || {
                            if let Err(e) = session(&tablet, &path, &device, profile, &model) {
                                let mut state = tablet.lock().unwrap();
                                *state = State {
                                    profile: profile.key.into(),
                                    cfg: state.cfg.clone(),
                                    status: e.to_string(),
                                    ..Default::default()
                                };
                            }
                        }),
                    );
                }
            }
            shared
                .lock()
                .unwrap()
                .retain(|path, _| workers.contains_key(path));
        }
        scan = (scan + 1) % 10;
        thread::sleep(Duration::from_millis(200));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn virtual_axes_follow_profile() {
        assert_eq!(
            axes(&crate::profiles::fixture::TABLET),
            [(0, 0, 2000, 20), (1, 0, 1000, 20), (24, 0, 1023, 0)]
        );
    }
    #[test]
    fn pen_name_uses_connected_model() {
        assert_eq!(
            pen_name("Parblo Intangbo S(F7)"),
            "Parblo Intangbo S (LibreDraw)"
        );
        assert_eq!(
            pen_name("Example Tablet Pro"),
            "Example Tablet Pro (LibreDraw)"
        );
        let long = pen_name(&"筆".repeat(80));
        assert!(long.len() <= 78 && long.ends_with(" (LibreDraw)"));
    }
}

#[test]
fn two_tablets_keep_separate_state_over_ipc() {
    use crate::profiles::fixture::TABLET;
    let shared = Shared::default();
    for (device, p) in [("a", &LEGACY), ("b", &TABLET)] {
        let state = State {
            cfg: Config::for_profile(p),
            profile: p.key.into(),
            ..Default::default()
        };
        shared
            .lock()
            .unwrap()
            .insert(device.into(), Arc::new(Mutex::new(state)));
    }
    let b = shared.lock().unwrap()[Path::new("b")].clone();
    b.lock().unwrap().report(&TABLET, &[18, 1]);
    let bytes = serde_json::to_vec(&snapshot_all(&shared)).unwrap();
    let states: BTreeMap<PathBuf, State> = serde_json::from_slice(&bytes).unwrap();
    assert!(states[Path::new("a")].pressed.is_empty());
    assert_eq!(states[Path::new("b")].pressed, [Control::Pad(18)]);
    shared.lock().unwrap().remove(Path::new("a"));
    assert_eq!(snapshot_all(&shared)[Path::new("b")].profile, TABLET.key);
}
