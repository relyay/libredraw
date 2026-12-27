use crate::driver::{Config, Language, MODES, OPEN_LIBREDRAW, State, chord};
use crate::profiles::Profile;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Control {
    Pad(usize),
    Pen(usize),
    Clockwise(usize),
    Counterclockwise(usize),
    Center(usize),
}
use Control::*;

impl Control {
    pub fn dial(self) -> Option<usize> {
        match self {
            Clockwise(n) | Counterclockwise(n) | Center(n) => Some(n),
            _ => None,
        }
    }
    pub fn pulse(self) -> bool {
        matches!(self, Clockwise(_) | Counterclockwise(_))
    }
    pub fn label(self, lang: Language) -> String {
        let (name, n) = match self {
            Pad(n) => ("Button", n),
            Pen(n) => ("Pen button", n),
            Clockwise(n) | Counterclockwise(n) | Center(n) => ("Dial", n),
        };
        format!("{} {n}", lang.text(name))
    }
    pub fn valid(self, a: &str) -> bool {
        (a == OPEN_LIBREDRAW && !self.pulse())
            || chord(a).is_some_and(|keys| keys.iter().all(|k| *k < 256 || matches!(self, Pen(_))))
    }
}

impl Profile {
    pub fn index(&self, control: Control) -> Option<usize> {
        self.controls.iter().position(|&(c, _)| c == control)
    }
    pub fn dial(&self, n: usize) -> Dial {
        Dial {
            cw: self.index(Clockwise(n)).unwrap(),
            ccw: self.index(Counterclockwise(n)).unwrap(),
            center: self.index(Center(n)),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Dial {
    pub cw: usize,
    pub ccw: usize,
    pub center: Option<usize>,
}
impl Dial {
    pub fn preset(self, c: &Config) -> Option<usize> {
        MODES
            .iter()
            .position(|&(_, a, b)| c.actions[self.cw] == a && c.actions[self.ccw] == b)
    }
    pub fn set_preset(self, c: &mut Config, i: usize) {
        let (_, a, b) = MODES[i];
        c.actions[self.cw] = a.into();
        c.actions[self.ccw] = b.into();
    }
    pub fn disabled(self, c: &Config) -> bool {
        self.preset(c) == Some(MODES.len() - 1)
    }
}

impl State {
    pub fn press(&mut self, c: Control, held: bool) {
        if held {
            if !self.pressed.contains(&c) {
                self.pressed.push(c)
            }
        } else {
            self.pressed.retain(|k| *k != c)
        }
    }
    pub fn release_pulses(&mut self) -> bool {
        let before = self.pressed.len();
        self.pressed.retain(|c| !c.pulse());
        self.pressed.len() != before
    }
    pub fn binding(&self, p: &Profile, c: Control) -> &str {
        let Some(i) = p.index(c) else { return "—" };
        if let Some(n) = c.dial() {
            if matches!(c, Center(_)) && (self.cfg.cycling(n) || p.dial(n).disabled(&self.cfg)) {
                return "—";
            }
            if let Some(&m) = self.modes.get(&n) {
                match c {
                    Clockwise(_) => return MODES[m].1,
                    Counterclockwise(_) => return MODES[m].2,
                    _ => {}
                }
            }
        }
        &self.cfg.actions[i]
    }
    // A held button must trigger a mode change or window request only once.
    pub fn report(&mut self, p: &Profile, b: &[u8]) -> Option<bool> {
        let previous = self.pressed.clone();
        if !(p.decode)(self, p, b) {
            return None;
        }
        let mut open = false;
        for &c in &self.pressed {
            if previous.contains(&c) || p.index(c).is_none() {
                continue;
            }
            if let Center(n) = c
                && self.cfg.cycling(n)
            {
                let dial = p.dial(n);
                if !dial.disabled(&self.cfg) {
                    let current = self
                        .modes
                        .get(&n)
                        .copied()
                        .or_else(|| dial.preset(&self.cfg))
                        .unwrap_or(0);
                    self.modes.insert(n, (current + 1) % (MODES.len() - 1));
                }
            }
            open |= self.binding(p, c) == OPEN_LIBREDRAW;
        }
        Some(open)
    }
}
