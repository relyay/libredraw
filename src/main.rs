mod devices;
mod display;
mod driver;
mod language;
mod profiles;
use driver::*;
mod config;
mod controls;
mod usb_profiles;
use controls::Control;
use eframe::egui::*;
use profiles::{LEGACY, PROFILES, Profile};
use std::collections::BTreeMap;
use std::{fs, path::PathBuf};
const INK: Color32 = Color32::from_gray(235);
mod artwork;
use std::{
    io::{Read, Write},
    os::linux::net::SocketAddrExt,
    os::unix::net::{SocketAddr, UnixDatagram, UnixListener, UnixStream},
    path::Path,
    time::Duration,
};
fn daemon(path: PathBuf, socket: PathBuf) {
    let lock = fs::File::create(path.with_file_name("instance.lock")).unwrap();
    if lock.try_lock().is_err() {
        eprintln!("LibreDraw is already running");
        return;
    }
    let _ = fs::remove_file(&socket);
    let listener = UnixListener::bind(socket).unwrap();
    let shared = Shared::default();
    let worker = shared.clone();
    std::thread::spawn(move || {
        for mut client in listener.incoming().flatten() {
            let _ = client.set_write_timeout(Some(Duration::from_millis(100)));
            let snapshot = snapshot_all(&worker);
            let _ = client.write_all(&serde_json::to_vec(&snapshot).unwrap());
        }
    });
    run(shared, path)
}
fn snapshot(socket: &Path) -> Option<BTreeMap<PathBuf, State>> {
    let mut client = UnixStream::connect(socket).ok()?;
    client
        .set_read_timeout(Some(Duration::from_millis(40)))
        .ok()?;
    let mut data = vec![];
    client.read_to_end(&mut data).ok()?;
    serde_json::from_slice(&data).ok()
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    profiles::validate()?;
    if std::env::args().nth(1).as_deref() == Some("--print-profile-rules") {
        profiles::write_udev_rules(profiles::PROFILES, std::io::stdout().lock())?;
        return Ok(());
    }
    let dir = PathBuf::from(std::env::var_os("HOME").unwrap()).join(".config/libredraw");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settings.json");
    let socket = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or(dir)
        .join("libredraw.sock");
    if std::env::args().any(|a| a == "--daemon") {
        daemon(path, socket);
        return Ok(());
    }
    display::ensure_display()?;
    // Abstract sockets disappear when the window closes, even after a crash.
    let address = SocketAddr::from_abstract_name(socket.as_os_str().as_encoded_bytes())?;
    let requests = match UnixDatagram::bind_addr(&address) {
        Ok(listener) => {
            listener.set_nonblocking(true)?;
            listener
        }
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            UnixDatagram::unbound()?.send_to_addr(&[1], &address)?;
            return Ok(());
        }
        Err(e) => return Err(e.into()),
    };
    let c = Config::load(&path, &LEGACY).unwrap_or_default();
    let icon =
        eframe::icon_data::from_png_bytes(include_bytes!("../packaging/libredraw.png")).unwrap();
    let logo =
        ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
    eframe::run_native(
        "LibreDraw",
        eframe::NativeOptions {
            viewport: ViewportBuilder::default()
                .with_icon(icon)
                .with_app_id("libredraw")
                .with_inner_size([1080., 710.])
                .with_min_inner_size([965., 665.]),
            ..Default::default()
        },
        Box::new(move |cc| {
            let ctx = &cc.egui_ctx;
            ctx.set_visuals(Visuals::dark());
            ctx.style_mut(|s| {
                s.text_styles
                    .insert(TextStyle::Body, FontId::proportional(15.));
                s.text_styles
                    .insert(TextStyle::Button, FontId::proportional(15.));
                s.visuals.selection.bg_fill = Color32::from_gray(74);
                s.visuals.widgets.inactive.weak_bg_fill = Color32::from_gray(48);
                s.visuals.widgets.hovered.weak_bg_fill = Color32::from_gray(62);
                s.visuals.selection.stroke = Stroke::new(1_f32, INK);
                s.visuals.hyperlink_color = INK;
                s.visuals.widgets.active.bg_fill = Color32::from_gray(76);
                s.spacing.item_spacing = vec2(8., 10.);
            });
            Ok(Box::new(App {
                profile: &LEGACY,
                selected: PathBuf::new(),
                logo: ctx.load_texture("logo", logo, TextureOptions::LINEAR),
                saved: c.clone(),
                c,
                path,
                socket,
                requests,
                tab: 0,
                sel: 0,
                msg: String::new(),
                confirm_close: false,
            }))
        }),
    )?;
    Ok(())
}
struct App {
    profile: &'static Profile,
    selected: PathBuf,
    logo: TextureHandle,
    c: Config,
    saved: Config,
    path: PathBuf,
    socket: PathBuf,
    requests: UnixDatagram,
    tab: usize,
    sel: usize,
    msg: String,
    confirm_close: bool,
}
const SIDEBAR_WIDTH: f32 = 290.;
const HEADING_HEIGHT: f32 = 80.;
const BG: Color32 = Color32::from_gray(18);
const PANEL: Color32 = Color32::from_gray(29);
const FAINT: Color32 = Color32::from_gray(165);
fn title(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).size(23.).strong().color(Color32::WHITE));
}
fn small(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).size(13.).color(FAINT));
}
const BUTTON_HEIGHT: f32 = 38.;

fn secondary(ui: &mut Ui, label: &str, width: f32) -> bool {
    ui.add_sized([width, BUTTON_HEIGHT], Button::new(label).corner_radius(10))
        .clicked()
}
fn accent(ui: &mut Ui, t: &str) -> bool {
    ui.add_sized(
        [142., BUTTON_HEIGHT],
        Button::new(RichText::new(t).color(BG).strong())
            .fill(INK)
            .corner_radius(10),
    )
    .clicked()
}
fn pressure_text(value: i32, maximum: i32, percent: bool) -> String {
    if maximum <= 0 {
        "—".into()
    } else if percent {
        format!("{:.1}%", 100. * value as f32 / maximum as f32)
    } else {
        value.to_string()
    }
}

fn preference(ui: &mut Ui, label: &str, enabled: &mut bool) {
    let (row, mut response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::click());
    if response.clicked() {
        *enabled = !*enabled;
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, *enabled, label));
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let visual = ui.style().interact(&response);
    let track = Rect::from_center_size(row.right_center() - vec2(20., 0.), vec2(40., 22.));
    let knob = track.center() + vec2(if *enabled { 9. } else { -9. }, 0.);
    let p = ui.painter();
    p.text(
        row.left_center(),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(15.),
        INK,
    );
    p.rect_filled(
        track,
        11,
        if *enabled {
            INK
        } else {
            Color32::from_gray(68)
        },
    );
    p.circle_filled(knob, 8., if *enabled { PANEL } else { FAINT });
    if response.hovered() || response.has_focus() {
        p.rect_stroke(track.expand(2.), 13, visual.fg_stroke, StrokeKind::Outside);
    }
}

impl App {
    fn select(&mut self, path: &Path, p: &'static Profile) {
        if self.c != self.saved {
            return;
        }
        self.selected = path.to_owned();
        if self.profile.key != p.key {
            self.profile = p;
            self.c = Config::load(&self.path, p).unwrap_or_else(|| Config::for_profile(p));
            self.saved = self.c.clone();
            self.sel = 0;
            self.msg.clear();
        }
    }
    fn editor(&mut self, ui: &mut Ui) {
        let lang = self.c.language;
        let tr = |s| lang.text(s);
        let widgets = &mut ui.visuals_mut().widgets;
        for w in [
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            w.corner_radius = 10.into();
        }
        let Some(&(control, _)) = self.profile.controls.get(self.sel) else {
            title(ui, self.profile.product);
            return;
        };
        let label = control.label(lang);
        if let Some(n) = control.dial() {
            let dial = self.profile.dial(n);
            title(ui, &label);
            small(ui, tr("Rotation action"));
            let preset = dial.preset(&self.c);
            for (i, (label, _, _)) in MODES.iter().enumerate() {
                let label = tr(label);
                let selected = preset == Some(i);
                if ui
                    .add_sized(
                        [ui.available_width(), 34.],
                        Button::new(label).selected(selected).corner_radius(8),
                    )
                    .clicked()
                {
                    dial.set_preset(&mut self.c, i)
                }
            }
            if preset.is_none() {
                small(ui, tr("Custom shortcut saved"))
            }
            if let Some(center) = dial.center
                && !dial.disabled(&self.c)
            {
                // Match the inset of the 22-point switch in its 36-point row.
                ui.add_space(7.);
                ui.separator();
                let mut cycle = self.c.cycling(n);
                preference(ui, tr("Press to cycle modes"), &mut cycle);
                if cycle != self.c.cycling(n) {
                    self.c.set_cycle(n, cycle)
                }
                if !cycle {
                    let mut display = lang.shortcut(&self.c.actions[center]);
                    ui.horizontal(|ui| {
                        ui.label(tr("Press"));
                        if ui
                            .add(
                                TextEdit::singleline(&mut display)
                                    .desired_width(120.)
                                    .margin(vec2(10., 6.)),
                            )
                            .changed()
                        {
                            self.c.actions[center] = Language::English.shortcut(&display);
                        }
                    });
                    if ui
                        .selectable_label(
                            self.c.actions[center] == OPEN_LIBREDRAW,
                            tr("Open LibreDraw"),
                        )
                        .clicked()
                    {
                        self.c.actions[center] = OPEN_LIBREDRAW.into();
                    }
                }
            }
            return;
        }

        let i = self.sel;
        title(ui, &label);
        small(ui, tr("Assignment"));
        let a = &mut self.c.actions[i];
        let mut display = lang.shortcut(a);
        if ui
            .add(
                TextEdit::singleline(&mut display)
                    .desired_width(260.)
                    .margin(vec2(12., 10.))
                    .font(FontId::proportional(18.)),
            )
            .changed()
        {
            *a = Language::English.shortcut(&display);
        }
        if control.valid(a) {
            small(ui, tr("Enter a shortcut or choose an action."))
        } else {
            ui.colored_label(Color32::LIGHT_RED, tr("Example shortcut   Ctrl+Shift+S"));
        }
        ui.add_space(4.);
        let options = if matches!(control, Control::Pen(_)) {
            [
                (tr("Right click"), "RMB"),
                (tr("Middle click"), "MMB"),
                (tr("Eraser"), "E"),
                (tr("Pan"), "Space"),
                (tr("Undo"), "Ctrl+Z"),
            ]
        } else {
            [
                (tr("Undo"), "Ctrl+Z"),
                (tr("Redo"), "Ctrl+Shift+Z"),
                (tr("Brush"), "B"),
                (tr("Eraser"), "E"),
                (tr("Pan"), "Space"),
            ]
        };
        for (label, k) in options
            .into_iter()
            .chain([(tr("Open LibreDraw"), OPEN_LIBREDRAW), (tr("Disable"), "—")])
        {
            let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::click());
            if res.clicked() {
                *a = k.into()
            }
            let on = a == k;
            let p = ui.painter();
            p.rect_filled(
                r,
                8,
                if on {
                    Color32::from_gray(66)
                } else if res.hovered() {
                    Color32::from_gray(65)
                } else {
                    Color32::from_gray(37)
                },
            );
            p.text(
                r.left_center() + vec2(11., 0.),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(14.),
                if on { INK } else { Color32::WHITE },
            );
            let right = r.right_center() - vec2(11., 0.);
            if k == OPEN_LIBREDRAW {
                let tip = right - vec2(0.5, 4.5);
                let stroke = Stroke::new(1.5_f32, FAINT);
                p.line_segment([tip + vec2(-9., 9.), tip], stroke);
                p.add(Shape::line(
                    vec![tip - vec2(7., 0.), tip, tip + vec2(0., 7.)],
                    stroke,
                ));
            } else {
                p.text(
                    right,
                    Align2::RIGHT_CENTER,
                    lang.shortcut(k),
                    FontId::proportional(13.),
                    FAINT,
                );
            }
        }
    }
    fn settings(&mut self, ui: &mut Ui, s: &State) {
        let tr = |s| self.c.language.text(s);
        if self.tab == 1 {
            title(ui, tr("Sensitivity"));
            ui.spacing_mut().slider_width = ui.available_width() - 62.;
            ui.allocate_ui(vec2(ui.spacing().slider_width, 16.), |ui| {
                ui.horizontal(|ui| {
                    small(ui, tr("Softer"));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        small(ui, tr("Firmer"));
                    });
                });
            });
            ui.add(Slider::new(&mut self.c.gamma, 0.3..=3.).fixed_decimals(2));
            ui.separator();
            let maximum = s.axes[2];
            let current = pressure_text(s.pos[2], maximum, self.c.pressure_percent);
            let peak = pressure_text(s.peak, maximum, self.c.pressure_percent);
            let suffix = if self.c.pressure_percent || maximum <= 0 {
                String::new()
            } else {
                format!(" / {maximum}")
            };
            small(
                ui,
                &format!("{}    {current}{suffix}", tr("Current pressure")),
            );
            let fraction = (s.pos[2] as f32 / maximum.max(1) as f32).clamp(0., 1.);
            let (track, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 16.), Sense::hover());
            ui.painter()
                .rect_filled(track, 8, ui.visuals().extreme_bg_color);
            if fraction > 0. {
                let fill =
                    Rect::from_min_size(track.min, vec2(track.width() * fraction, track.height()));
                ui.painter().with_clip_rect(track).rect_filled(fill, 8, INK);
            }
            ui.label(format!("{}    {peak}", tr("Peak pressure")));
            if self.profile.tilt.is_some() {
                ui.label(format!(
                    "{}    {}°   /   {}°",
                    tr("Tilt"),
                    s.pos[3],
                    s.pos[4]
                ));
            }
        } else {
            title(ui, tr("Working area"));
            small(ui, tr("Percentage of the active surface"));
            ui.spacing_mut().slider_width = ui.available_width() - 62.;
            for (name, value) in [
                (tr("Width"), &mut self.c.width),
                (tr("Height"), &mut self.c.height),
            ] {
                ui.label(name);
                ui.add(
                    Slider::new(value, 0.1..=1.)
                        .step_by(0.01)
                        .custom_formatter(|n, _| format!("{:.0}%", 100. * n)),
                );
            }
            let [x, y] = self.c.offset;
            small(
                ui,
                &format!(
                    "{}  {:.1}%     {}  {:.1}%",
                    tr("Left"),
                    x * (1. - self.c.width) * 100.,
                    tr("Top"),
                    y * (1. - self.c.height) * 100.
                ),
            );
            ui.horizontal(|ui| {
                let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.;
                if secondary(ui, tr("Center"), width) {
                    self.c.offset = [0.5; 2]
                }
                if secondary(ui, tr("Full area"), width) {
                    self.c.width = 1.;
                    self.c.height = 1.;
                    self.c.offset = [0.5; 2]
                }
            });
            ui.checkbox(&mut self.c.flip, tr("Rotate 180°"));
            ui.separator();
            small(ui, tr("Pen coordinates"));
            ui.label(format!("X   {}      Y   {}", s.pos[0], s.pos[1]));
        }
    }
    fn handle_close(&mut self, ctx: &Context) {
        if ctx.input(|i| i.viewport().close_requested()) && self.c != self.saved {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.confirm_close = true;
        }
        if !self.confirm_close {
            return;
        }

        let lang = self.c.language;
        let tr = |s| lang.text(s);
        let dialog = Modal::new(Id::new("confirm_close"))
            .frame(
                Frame::popup(&ctx.style())
                    .fill(PANEL)
                    .inner_margin(22)
                    .corner_radius(12),
            )
            .show(ctx, |ui| {
                title(ui, tr("Save changes?"));
                ui.label(tr("Unsaved changes will be lost."));
                ui.add_space(10.);
                ui.horizontal(|ui| {
                    if secondary(ui, tr("Don’t save"), 145.) {
                        self.c = self.saved.clone();
                        self.confirm_close = false;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    if secondary(ui, tr("Cancel"), 110.) {
                        self.confirm_close = false;
                    }
                    if accent(ui, tr("Save")) {
                        self.confirm_close = false;
                        self.save();
                        if self.c == self.saved {
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                        }
                    }
                });
            });
        if dialog.should_close() {
            self.confirm_close = false;
        }
    }

    fn save(&mut self) {
        // Discard incomplete edits to a dial press when that field is hidden.
        for (i, &(control, default)) in self.profile.controls.iter().enumerate() {
            if let Control::Center(n) = control
                && (self.c.cycling(n) || self.profile.dial(n).disabled(&self.c))
                && !control.valid(&self.c.actions[i])
            {
                self.c.actions[i] = self
                    .saved
                    .actions
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| default.into());
            }
        }
        if let Some(i) = self.c.invalid(self.profile) {
            self.tab = 0;
            self.sel = i;
            self.msg = "Check the shortcut".into();
            return;
        }
        match self.c.store(&self.path, self.profile) {
            Ok(_) => {
                self.saved = self.c.clone();
                self.msg.clear()
            }
            Err(e) => self.msg = e.to_string(),
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        let lang = self.c.language;
        let tr = |s| lang.text(s);
        while let Ok(1) = self.requests.recv(&mut [0]) {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        self.handle_close(ctx);
        ctx.request_repaint_after(Duration::from_millis(45));
        let snapshot = snapshot(&self.socket);
        let offline = if snapshot.is_some() {
            "Connect your tablet via USB"
        } else {
            "Service stopped"
        };
        let states = snapshot.unwrap_or_default();
        let fallback = State {
            status: offline.into(),
            ..State::default()
        };
        if self.c == self.saved
            && let Some((path, state)) = states
                .get_key_value(&self.selected)
                .or_else(|| states.iter().find(|(_, s)| s.axes[0] > 0))
                .or_else(|| states.first_key_value())
            && let Some(p) = PROFILES.iter().find(|p| p.key == state.profile)
        {
            self.select(path, p);
        }
        let s = states
            .get(&self.selected)
            .filter(|s| s.profile == self.profile.key)
            .unwrap_or(&fallback);
        TopBottomPanel::top("top")
            .frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(22, 8)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let center = ui.available_rect_before_wrap().center().x;
                    let logo = ui.image((self.logo.id(), vec2(44., 44.)));
                    ui.painter().text(
                        pos2(center, logo.rect.center().y),
                        Align2::CENTER_CENTER,
                        "LibreDraw",
                        FontId::proportional(23.),
                        Color32::WHITE,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let color = if s.status.starts_with("USB · ") || s.status == "USB connected"
                        {
                            INK
                        } else {
                            Color32::LIGHT_RED
                        };
                        let status = lang.text(&s.status);
                        ui.set_max_width(center - 120.);
                        if states.len() > 1 {
                            ui.add_enabled_ui(self.c == self.saved, |ui| {
                                ComboBox::from_id_salt("tablet")
                                    .selected_text(status)
                                    .show_ui(ui, |ui| {
                                        for (path, state) in &states {
                                            let name = format!(
                                                "{} · {}",
                                                lang.text(&state.status),
                                                path.display()
                                            );
                                            if ui
                                                .selectable_label(path == &self.selected, name)
                                                .clicked()
                                            {
                                                self.selected = path.clone();
                                            }
                                        }
                                    });
                            });
                            return;
                        }
                        let label =
                            ui.add(Label::new(RichText::new(status).color(color)).truncate());
                        if label.rect.width() >= center - 121. {
                            label.on_hover_text(status);
                        }
                    });
                });
                ui.horizontal(|ui| {
                    let tabs_width = 535. + 3. * ui.spacing().item_spacing.x;
                    ui.add_space((ui.available_width() - tabs_width) / 2.);
                    for (i, t) in [
                        tr("Device"),
                        tr("Pressure"),
                        tr("Working area"),
                        tr("Settings"),
                    ]
                    .iter()
                    .enumerate()
                    {
                        if ui
                            .add_sized(
                                [if i == 2 { 160. } else { 125. }, 36.],
                                Button::new(RichText::new(*t).color(if self.tab == i {
                                    INK
                                } else {
                                    FAINT
                                }))
                                .corner_radius(10)
                                .frame(self.tab == i),
                            )
                            .clicked()
                        {
                            self.tab = i
                        }
                    }
                });
            });
        TopBottomPanel::bottom("bottom")
            .frame(Frame::new().fill(BG).inner_margin(18))
            .show(ctx, |ui| {
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), BUTTON_HEIGHT),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        let changed = self.c != self.saved;
                        if !changed {
                            self.msg.clear();
                        } else if self.msg.is_empty() {
                            small(ui, tr("Unsaved changes"));
                        } else {
                            small(ui, lang.text(&self.msg));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !changed {
                                ui.disable();
                            }
                            if accent(ui, tr("Apply")) {
                                self.save()
                            }
                            if secondary(ui, tr("Cancel"), 110.) {
                                self.c = self.saved.clone();
                                self.msg.clear()
                            }
                        });
                    },
                );
            });
        // Keep the title anchored to the device drawing even on the full-width settings page.
        let mut canvas = ctx.available_rect().shrink(20.);
        canvas.max.x -= SIDEBAR_WIDTH;
        canvas.min.y += HEADING_HEIGHT;
        let left = artwork::content_bounds(canvas).left();
        if self.tab == 3 {
            CentralPanel::default()
                .frame(Frame::new().fill(BG).inner_margin(20))
                .show(ctx, |ui| {
                    let inset = left - ui.cursor().left();
                    let mut bounds = ui.available_rect_before_wrap().shrink2(vec2(inset, 0.));
                    bounds.min.x = left;
                    ui.scope_builder(UiBuilder::new().max_rect(bounds), |ui| {
                        title(ui, tr("Settings"));
                        small(
                            ui,
                            tr("Choose your language and how tablet and pressure data appear."),
                        );
                        ui.add_space((canvas.top() - ui.cursor().top()).max(0.));
                        Frame::new()
                            .fill(PANEL)
                            .corner_radius(16)
                            .inner_margin(22)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.allocate_ui_with_layout(
                                    vec2(ui.available_width(), 36.),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(tr("Interface language")).color(INK),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                for (value, label) in [
                                                    (Language::English, "English"),
                                                    (
                                                        Language::Russian,
                                                        Language::Russian.text("Russian"),
                                                    ),
                                                ] {
                                                    if ui
                                                        .add_sized(
                                                            [108., 36.],
                                                            Button::new(label)
                                                                .selected(self.c.language == value)
                                                                .corner_radius(10),
                                                        )
                                                        .clicked()
                                                    {
                                                        self.c.language = value;
                                                    }
                                                }
                                            },
                                        );
                                    },
                                );
                                ui.separator();
                                preference(
                                    ui,
                                    tr("Show tooltips for tablet and pen buttons"),
                                    &mut self.c.show_tooltips,
                                );
                                preference(
                                    ui,
                                    tr("Show pen position on the tablet and in the working area"),
                                    &mut self.c.show_pen_position,
                                );
                                preference(
                                    ui,
                                    tr("Show grid on the pressure graph and in the working area"),
                                    &mut self.c.show_grid,
                                );
                                preference(
                                    ui,
                                    tr("Show current and peak pressure as percentages"),
                                    &mut self.c.pressure_percent,
                                );
                                ui.separator();
                                ui.allocate_ui_with_layout(
                                    vec2(ui.available_width(), 38.),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(tr(
                                                "Reset all settings and button assignments",
                                            ))
                                            .color(INK),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if secondary(ui, tr("Defaults"), 160.) {
                                                    self.c = Config::for_profile(self.profile);
                                                    self.msg.clear();
                                                }
                                            },
                                        );
                                    },
                                );
                            });
                    });
                });
            return;
        }
        SidePanel::right("edit")
            .resizable(false)
            .exact_width(SIDEBAR_WIDTH)
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(22, 20)),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical()
                    .id_salt(self.tab)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if self.tab == 0 {
                            self.editor(ui)
                        } else {
                            self.settings(ui, s)
                        }
                    });
            });
        CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(20))
            .show(ctx, |ui| {
                let heading = Rect::from_min_max(pos2(left, ui.cursor().top()), canvas.right_top());
                ui.scope_builder(UiBuilder::new().max_rect(heading), |ui| {
                    title(
                        ui,
                        [tr("Tablet and pen"), tr("Pressure curve"), tr("Input area")][self.tab],
                    );
                    small(
                        ui,
                        [
                            tr("Select a tablet key, the dial or a pen button."),
                            tr("Drag the curve, then test pressure with the pen."),
                            tr("Drag the frame to move it or pull an edge to resize it."),
                        ][self.tab],
                    );
                });
                ui.add_space((canvas.top() - ui.cursor().top()).max(0.));
                artwork::draw(ui, self, s);
            });
    }
}

#[test]
fn pressure_readout() {
    assert_eq!(pressure_text(0, 0, true), "—");
    assert_eq!(pressure_text(4096, 8191, false), "4096");
    assert_eq!(pressure_text(4096, 8191, true), "50.0%");
    assert_eq!(pressure_text(8191, 8191, true), "100.0%");
}

#[test]
fn toggle_preference_from_label_and_switch() {
    let ctx = Context::default();
    let mut enabled = false;
    let mut frame = |events| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400., 50.))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                preference(ui, "Grid", &mut enabled);
            });
        });
        enabled
    };
    assert!(!frame(vec![]));
    for (x, expected) in [(16., true), (380., false)] {
        let pos = pos2(x, 18.);
        let click = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![Event::PointerMoved(pos), click(true)]);
        assert_eq!(frame(vec![click(false)]), expected);
    }
}

#[cfg(test)]
fn test_app(ctx: &Context) -> App {
    let c = Config {
        language: Language::English,
        ..Default::default()
    };
    App {
        profile: &LEGACY,
        selected: PathBuf::new(),
        logo: ctx.load_texture("test", ColorImage::example(), Default::default()),
        saved: c.clone(),
        c,
        path: Default::default(),
        socket: Default::default(),
        requests: UnixDatagram::unbound().unwrap(),
        tab: 0,
        sel: 0,
        msg: String::new(),
        confirm_close: false,
    }
}

#[test]
fn confirm_close_only_when_modified() {
    let ctx = Context::default();
    let mut app = test_app(&ctx);
    let frame = |app: &mut App, close: bool, events| {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1080., 710.))),
            events,
            ..Default::default()
        };
        if close {
            input
                .viewports
                .get_mut(&ViewportId::ROOT)
                .unwrap()
                .events
                .push(ViewportEvent::Close);
        }
        ctx.run(input, |ctx| app.handle_close(ctx))
    };
    frame(&mut app, true, vec![]);
    assert!(!app.confirm_close);
    app.c.show_grid = false;
    for label in ["Cancel", "Save", "Don’t save"] {
        let request = frame(&mut app, true, vec![]);
        assert!(
            request.viewport_output[&ViewportId::ROOT]
                .commands
                .iter()
                .any(|cmd| matches!(cmd, ViewportCommand::CancelClose))
        );
        let output = frame(&mut app, false, vec![]);
        let pos = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                epaint::Shape::Text(t) if t.galley.text() == label => Some(t.pos + vec2(5., 5.)),
                _ => None,
            })
            .unwrap();
        let click = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(&mut app, false, vec![Event::PointerMoved(pos), click(true)]);
        let result = frame(&mut app, false, vec![click(false)]);
        assert!(!app.confirm_close);
        let closed = result.viewport_output[&ViewportId::ROOT]
            .commands
            .iter()
            .any(|cmd| matches!(cmd, ViewportCommand::Close));
        assert_eq!(closed, label == "Don’t save");
        assert_eq!(app.c.show_grid, closed);
        // The empty test path makes saving fail.
        if label == "Save" {
            assert!(!app.msg.is_empty());
        }
    }
}

#[test]
fn assign_libredraw_from_button_editor() {
    let ctx = Context::default();
    let mut app = test_app(&ctx);
    let mut frame = |events| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(246., 550.))),
            events,
            ..Default::default()
        };
        let mut target = None;
        let output = ctx.run(input, |ctx| {
            CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                app.editor(ui);
            });
        });
        for shape in output.shapes {
            if let epaint::Shape::Text(text) = shape.shape
                && text.galley.text() == "Open LibreDraw"
            {
                target = Some(text.pos + vec2(5., 5.));
            }
        }
        target.unwrap()
    };
    let pos = frame(vec![]);
    let click = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(vec![Event::PointerMoved(pos), click(true)]);
    frame(vec![click(false)]);
    assert_eq!(app.c.actions[0], OPEN_LIBREDRAW);
    assert!(Control::Pad(1).valid(OPEN_LIBREDRAW));
    assert!(!Control::Clockwise(1).valid(OPEN_LIBREDRAW));
}
