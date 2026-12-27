use super::*;
// The tablet and its labels span -60..631 in drawing coordinates.
pub(crate) fn scale(r: Rect) -> f32 {
    (r.width() / 710.).min(r.height() / 455.)
}

pub fn content_bounds(r: Rect) -> Rect {
    let size = vec2(691., 412.) * scale(r);
    Rect::from_min_size(pos2(r.center().x - size.x / 2., r.top()), size)
}

pub fn draw(ui: &mut Ui, app: &mut App, s: &State) {
    let (r, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    let z = scale(r);
    let p = ui.painter().clone();
    let gray = Color32::from_gray;
    let line = |a, b, w: f32, col| {
        p.line_segment([a, b], Stroke::new(w * z, col));
    };
    if app.tab == 1 {
        let a = content_bounds(r);
        p.rect_filled(a, 16, PANEL);
        let a = a.shrink(26.);
        if app.c.show_grid {
            for i in 0..=8 {
                let f = i as f32 / 8.;
                line(
                    a.left_top() + vec2(f * a.width(), 0.),
                    a.left_bottom() + vec2(f * a.width(), 0.),
                    1.,
                    gray(62),
                );
                line(
                    a.left_top() + vec2(0., f * a.height()),
                    a.right_top() + vec2(0., f * a.height()),
                    1.,
                    gray(62),
                );
            }
        }
        pressure_drag(ui, a, &mut app.c.gamma);
        let point =
            |x: f32| a.left_bottom() + vec2(a.width() * x, -a.height() * x.powf(app.c.gamma));
        line(a.left_bottom(), a.right_top(), 1., FAINT);
        for i in 0..100 {
            line(
                point(i as f32 / 100.),
                point((i + 1) as f32 / 100.),
                3.,
                INK,
            );
        }
        p.circle_filled(point(0.5), 8., INK);
        p.circle_filled(point(0.5), 5., PANEL);
        let x = (s.pos[2] as f32 / s.axes[2].max(1) as f32).powf(1. / s.cfg.gamma);
        p.circle_filled(point(x), 7., Color32::WHITE);
        return;
    }
    if app.tab == 2 {
        let frame = content_bounds(r);
        let bounds = frame.shrink(19. * z);
        let active =
            Rect::from_center_size(bounds.center(), surface_size(app.profile, bounds.size()));
        p.rect_filled(frame, 16, gray(42));
        p.rect_filled(active, 2, gray(25));
        if app.c.show_grid {
            for i in 1..10 {
                let t = i as f32 / 10.;
                let v = active.min + active.size() * t;
                line(
                    pos2(v.x, active.top()),
                    pos2(v.x, active.bottom()),
                    1.,
                    gray(39),
                );
                line(
                    pos2(active.left(), v.y),
                    pos2(active.right(), v.y),
                    1.,
                    gray(39),
                );
            }
        }
        crop(ui, active, &mut app.c);
        if s.near && app.c.show_pen_position {
            p.circle_filled(
                active.min + active.size() * vec2(s.raw[0], s.raw[1]),
                4. * z,
                INK,
            );
        }
        return;
    }
    if let Some(draw) = app.profile.artwork {
        draw(ui, app, s, r);
    } else {
        generic(ui, app, s, r)
    }
}

fn surface_size(p: &Profile, available: Vec2) -> Vec2 {
    let mm = vec2(
        p.axes[0] as f32 / p.resolution[0] as f32,
        p.axes[1] as f32 / p.resolution[1] as f32,
    );
    mm * (available.x / mm.x).min(available.y / mm.y)
}

// A usable editor for new models even before a custom illustration exists.
fn generic(ui: &mut Ui, app: &mut App, s: &State, r: Rect) {
    ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
        let p = app.profile;
        let lang = app.c.language;
        let size = surface_size(p, vec2(r.width(), 0.52 * r.height()));
        let surface = Rect::from_center_size(r.center_top() + vec2(0., size.y / 2.), size);
        ui.painter().rect_filled(surface, 12, PANEL);
        if s.near && app.c.show_pen_position {
            ui.painter().circle_filled(
                surface.min + surface.size() * vec2(s.raw[0], s.raw[1]),
                4.,
                INK,
            );
        }
        ui.add_space(size.y + 14.);
        ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (i, &(c, _)) in p.controls.iter().enumerate() {
                    if matches!(c, Control::Counterclockwise(_) | Control::Center(_)) {
                        continue;
                    }
                    let active = s
                        .pressed
                        .iter()
                        .any(|&held| held == c || (c.dial().is_some() && held.dial() == c.dial()));
                    let mut label = c.label(lang);
                    if let Some(n) = c.dial() {
                        if let Some(mode) = s
                            .modes
                            .get(&n)
                            .copied()
                            .or_else(|| p.dial(n).preset(&app.c))
                        {
                            label += &format!(" · {}", lang.text(MODES[mode].0));
                        }
                    } else {
                        label += &format!(" · {}", lang.shortcut(&app.c.actions[i]))
                    }
                    if ui
                        .add(
                            Button::new(label)
                                .selected(active || app.sel == i)
                                .min_size(vec2(120., 36.)),
                        )
                        .clicked()
                    {
                        app.sel = i
                    }
                }
            });
        });
    });
}

// A drag keeps its original handle and bounds until release, even beyond the tablet.
#[derive(Clone, Copy)]
struct Drag {
    start: Pos2,
    bounds: Rect,
    edges: [i8; 2],
}
fn bounds(c: &Config) -> Rect {
    let size = vec2(c.width, c.height);
    Rect::from_min_size(
        pos2(c.offset[0] * (1. - size.x), c.offset[1] * (1. - size.y)),
        size,
    )
}
fn adjust(c: &mut Config, d: Drag, delta: Vec2) {
    for i in 0..2 {
        let mut lo = d.bounds.min[i];
        let mut hi = d.bounds.max[i];
        match d.edges[i] {
            -1 => lo = (lo + delta[i]).clamp(0., (hi - 0.1).max(0.)),
            1 => hi = (hi + delta[i]).clamp((lo + 0.1).min(1.), 1.),
            _ if d.edges == [0, 0] => {
                let shift = delta[i].clamp(-lo, (1. - hi).max(0.));
                lo += shift;
                hi += shift;
            }
            _ => continue,
        }
        let size = (hi - lo).clamp(0.1, 1.);
        c.offset[i] = if size >= 1. {
            0.5
        } else {
            (lo / (1. - size)).clamp(0., 1.)
        };
        if i == 0 {
            c.width = size
        } else {
            c.height = size
        }
    }
}
fn crop(ui: &Ui, active: Rect, c: &mut Config) {
    let screen = |r: Rect| {
        Rect::from_min_size(
            active.min + active.size() * r.min.to_vec2(),
            active.size() * r.size(),
        )
    };
    let r = screen(bounds(c));
    let id = ui.id().with("crop");
    let res = ui.interact(r.expand(7.), id, Sense::drag());
    let hit = |pos: Pos2| {
        [0usize, 1].map(|i| {
            if (pos[i] - r.min[i]).abs() < 8. {
                -1
            } else if (pos[i] - r.max[i]).abs() < 8. {
                1
            } else {
                0
            }
        })
    };
    if res.drag_started()
        && let Some(start) = ui.input(|i| i.pointer.press_origin())
    {
        ui.data_mut(|m| {
            m.insert_temp(
                id,
                Drag {
                    start,
                    bounds: bounds(c),
                    edges: hit(start),
                },
            )
        });
    }
    let drag = ui.data(|m| m.get_temp::<Drag>(id));
    if let Some(d) = drag
        && (res.dragged() || res.drag_stopped())
        && let Some(pos) = res.interact_pointer_pos()
    {
        adjust(c, d, (pos - d.start) / active.size());
    }
    if res.drag_stopped() {
        ui.data_mut(|m| m.remove::<Drag>(id));
    }
    if res.hovered() || res.dragged() {
        let edges = drag
            .map(|d| d.edges)
            .unwrap_or_else(|| hit(ui.input(|i| i.pointer.hover_pos()).unwrap_or_default()));
        ui.ctx().set_cursor_icon(match edges {
            [0, 0] => CursorIcon::Move,
            [0, _] => CursorIcon::ResizeVertical,
            [_, 0] => CursorIcon::ResizeHorizontal,
            [x, y] if x == y => CursorIcon::ResizeNwSe,
            _ => CursorIcon::ResizeNeSw,
        });
    }
    let r = screen(bounds(c));
    let p = ui.painter();
    p.rect_filled(r, 2, Color32::from_white_alpha(20));
    p.rect_stroke(r, 2, Stroke::new(1.5_f32, INK), StrokeKind::Inside);
    for point in [
        r.left_top(),
        r.center_top(),
        r.right_top(),
        r.right_center(),
        r.right_bottom(),
        r.center_bottom(),
        r.left_bottom(),
        r.left_center(),
    ] {
        p.rect_filled(Rect::from_center_size(point, vec2(8., 8.)), 2, INK);
    }
}
#[test]
fn resize_and_move() {
    let ctx = Context::default();
    let mut c = Config::default();
    let mut frame = |events: Vec<Event>| {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(650., 470.))),
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                    crop(
                        ui,
                        Rect::from_min_size(pos2(50., 50.), vec2(500., 300.)),
                        &mut c,
                    );
                });
            },
        );
        bounds(&c)
    };
    frame(vec![]);
    let mut drag = |from: Pos2, to: Pos2| {
        let click = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![Event::PointerMoved(from), click(from, true)]);
        frame(vec![Event::PointerMoved(to)]);
        frame(vec![click(to, false)])
    };
    let r = drag(pos2(550., 350.), pos2(300., 200.));
    assert_eq!(r.size(), vec2(0.5, 0.5));
    let r = drag(pos2(150., 120.), pos2(300., 240.));
    assert!((r.min - pos2(0.3, 0.4)).length() < 0.001);
    let r = drag(pos2(300., 240.), pos2(600., 450.));
    assert_eq!(r.max, pos2(1., 1.));
}

fn pressure_drag(ui: &Ui, plot: Rect, gamma: &mut f32) {
    let drag = ui
        .interact(plot, ui.id().with("pressure"), Sense::drag())
        .on_hover_and_drag_cursor(CursorIcon::Grab);
    if drag.dragged_by(PointerButton::Primary)
        && let Some(pos) = drag.interact_pointer_pos()
    {
        // Fit y = x^gamma through the pointer, avoiding singularities at the edges.
        let x = ((pos.x - plot.left()) / plot.width()).clamp(0.001, 0.999);
        let y = ((plot.bottom() - pos.y) / plot.height()).clamp(0.000001, 1.);
        *gamma = (y.ln() / x.ln()).clamp(0.3, 3.);
    }
}

#[test]
fn drag_pressure_curve() {
    let ctx = Context::default();
    let mut gamma = 1.;
    let mut frame = |events| {
        let _ = ctx.run(
            RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    pressure_drag(
                        ui,
                        Rect::from_min_max(pos2(20., 20.), pos2(220., 220.)),
                        &mut gamma,
                    );
                });
            },
        );
        gamma
    };
    let button = |pressed| Event::PointerButton {
        pos: pos2(120., 120.),
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let moved = |y| Event::PointerMoved(pos2(120., y));
    frame(vec![]);
    frame(vec![moved(120.), button(true)]);
    assert!((frame(vec![moved(170.)]) - 2.).abs() < 0.001);
    assert_eq!(frame(vec![moved(240.)]), 3.);
    assert_eq!(frame(vec![moved(10.)]), 0.3);
    frame(vec![button(false)]);
    let released = frame(vec![]);
    assert_eq!(frame(vec![moved(170.)]), released);
}

#[test]
fn generic_button_pointer() {
    use crate::profiles::fixture::TABLET;
    let ctx = Context::default();
    let mut app = test_app(&ctx);
    app.select(Path::new("/dev/test"), &TABLET);
    app.c.language = Language::English;
    let mut frame = |events| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(710., 470.))),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            CentralPanel::default()
                .frame(Frame::NONE)
                .show(ctx, |ui| draw(ui, &mut app, &State::default()));
        })
    };
    let output = frame(vec![]);
    let pos = output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            epaint::Shape::Text(t) if t.galley.text().starts_with("Button 8 ") => {
                Some(t.pos + vec2(3., 4.))
            }
            _ => None,
        })
        .unwrap();
    let click = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    frame(vec![Event::PointerMoved(pos), click(true)]);
    frame(vec![click(false)]);
    assert_eq!(app.sel, 7);
}
