use crate::{
    driver::{Config, OPEN_LIBREDRAW},
    profiles::{LEGACY, Profile},
};
use serde_json::Value;
use std::{fs, io, path::Path};

const GLOBAL: &[&str] = &[
    "language",
    "show_tooltips",
    "show_pen_position",
    "show_grid",
    "pressure_percent",
];

impl Config {
    pub fn for_profile(p: &Profile) -> Self {
        Self {
            actions: p.controls.iter().map(|(_, a)| (*a).into()).collect(),
            ..Self::default()
        }
    }
    pub fn cycling(&self, n: usize) -> bool {
        if n == 1 {
            self.cycle
        } else {
            self.extra_cycles.get(&n).copied().unwrap_or(true)
        }
    }
    pub fn set_cycle(&mut self, n: usize, v: bool) {
        if n == 1 {
            self.cycle = v
        } else {
            self.extra_cycles.insert(n, v);
        }
    }
    pub fn invalid(&self, p: &Profile) -> Option<usize> {
        p.controls
            .iter()
            .zip(&self.actions)
            .position(|(&(c, _), a)| !c.valid(a))
    }
    fn parse(doc: &Value, p: &Profile) -> Option<Self> {
        // Keep the original top-level fields for the legacy tablet. Other profiles
        // share only UI preferences and use a stable key independent of USB IDs.
        let mut data = if p.key == LEGACY.key {
            doc.clone()
        } else {
            let mut data = doc
                .get("devices")
                .and_then(|v| v.get(p.key))
                .cloned()
                .unwrap_or_else(|| serde_json::json!({}));
            if !data.is_object() {
                return None;
            }
            for &k in GLOBAL {
                if let Some(v) = doc.get(k) {
                    data[k] = v.clone()
                }
            }
            data
        };
        if !data.is_object() {
            return None;
        }
        if p.key != LEGACY.key
            && let Some(bindings) = data.get("bindings")
        {
            let bindings: Vec<(crate::controls::Control, String)> =
                serde_json::from_value(bindings.clone()).ok()?;
            let actions: Vec<_> = p
                .controls
                .iter()
                .map(|&(control, default)| {
                    bindings
                        .iter()
                        .find(|(c, _)| *c == control)
                        .map_or(default, |(_, action)| action.as_str())
                })
                .collect();
            data["actions"] = serde_json::to_value(actions).ok()?;
        }
        if data.get("actions").is_none() {
            data["actions"] = serde_json::to_value(Self::for_profile(p).actions).ok()?
        }
        let mut c: Config = serde_json::from_value(data).ok()?;
        if c.actions.len() != p.controls.len() {
            return None;
        }
        for action in &mut c.actions {
            if action == crate::driver::Language::Russian.text("Settings") {
                *action = OPEN_LIBREDRAW.into()
            } else {
                *action = crate::driver::Language::English.shortcut(action);
            }
        }
        (c.invalid(p).is_none()
            && (0.1..=1.).contains(&c.width)
            && (0.1..=1.).contains(&c.height)
            && c.offset.iter().all(|x| (0.0..=1.).contains(x))
            && (0.3..=3.).contains(&c.gamma))
        .then_some(c)
    }
    pub fn load(path: &Path, p: &Profile) -> Option<Self> {
        Self::parse(&serde_json::from_slice(&fs::read(path).ok()?).ok()?, p)
    }
    fn merge(&self, doc: &mut Value, p: &Profile) -> io::Result<()> {
        if !doc.is_object() || doc.get("devices").is_some_and(|v| !v.is_object()) {
            return Err(io::Error::other("Invalid settings.json"));
        }
        let mut device = serde_json::to_value(self)?;
        let fields = device.as_object_mut().unwrap();
        for &k in GLOBAL {
            doc[k] = fields.remove(k).unwrap()
        }
        if p.key == LEGACY.key {
            doc.as_object_mut().unwrap().append(fields);
        } else {
            // Bind by control identity so inserting or reordering buttons is safe.
            fields.remove("actions");
            let bindings: Vec<_> = p
                .controls
                .iter()
                .zip(&self.actions)
                .map(|(&(c, _), a)| (c, a))
                .collect();
            device["bindings"] = serde_json::to_value(bindings)?;
            doc["devices"][p.key] = device;
        }
        Ok(())
    }
    pub fn store(&self, path: &Path, p: &Profile) -> io::Result<()> {
        let mut doc = match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => serde_json::json!({}),
            Err(e) => return Err(e),
        };
        self.merge(&mut doc, p)?;
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, serde_json::to_vec_pretty(&doc)?)?;
        fs::rename(tmp, path)
    }
}

#[test]
fn per_model_settings_preserve_legacy_actions_and_global_preferences() {
    use crate::profiles::fixture::TABLET;
    let mut doc = serde_json::json!({"actions":["Ctrl+Z","Ctrl+Shift+Z","B","E","Space",crate::driver::Language::Russian.text("Settings"),crate::driver::Language::Russian.text("RMB"),crate::driver::Language::Russian.text("MMB"),"RightBrace","LeftBrace","Tab"],"gamma":1.7,"cycle":false});
    let old = Config::parse(&doc, &LEGACY).unwrap();
    assert_eq!(old.actions[5], OPEN_LIBREDRAW);
    assert!(!old.cycle);
    let mut other = Config::parse(&doc, &TABLET).unwrap();
    assert_eq!(other.gamma, 1.);
    other.actions[17] = "Space".into();
    other.gamma = 2.2;
    other.show_grid = false;
    other.merge(&mut doc, &TABLET).unwrap();
    let mut f7 = Config::parse(&doc, &LEGACY).unwrap();
    assert_eq!(f7.gamma, 1.7);
    assert!(!f7.show_grid);
    f7.gamma = 0.8;
    f7.merge(&mut doc, &LEGACY).unwrap();
    assert!(Config::parse(&doc, &TABLET).unwrap() == other);
    assert_eq!(doc["gamma"], 0.8_f32);
    use crate::controls::Control::Pad;
    let revised = Profile {
        controls: &[(Pad(18), "E"), (Pad(19), "B")],
        ..TABLET
    };
    assert_eq!(
        Config::parse(&doc, &revised).unwrap().actions,
        ["Space", "B"]
    );
}
