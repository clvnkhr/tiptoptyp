//! A finite Settings-only animation. The editor's actual particle generator,
//! shaders, feedback envelopes and reveal painter run without editor input.
use super::*;
use crate::settings::RevealAnimation;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Demo {
    Edit(Action),
    Cursor,
}

impl Demo {
    fn label(self) -> &'static str {
        match self {
            Self::Edit(action) => action.label(),
            Self::Cursor => "Cursor movement",
        }
    }
}

struct Playback {
    state: State,
    demo: Demo,
    options: EditorEffectSettings,
    origin: Pos2,
    started: f64,
}

impl Playback {
    fn start(
        context: &egui::Context,
        demo: Demo,
        options: EditorEffectSettings,
        rect: Rect,
    ) -> Self {
        let clock = clock::Clock::for_context(context);
        let started = clock.now(context);
        let origin = rect.center();
        let mut state = State {
            clock,
            trail: options.cursor_trail,
            ..Default::default()
        };
        if let Demo::Edit(action) = demo {
            state.action = action;
            let selected = *options.effect(action);
            let frame = context.cumulative_frame_nr();
            if let Some(style) = selected.particles {
                state.style = style;
                let changed = if options.scale_with_edit
                    && matches!(action, Action::Paste | Action::Cut | Action::Delete)
                {
                    64
                } else {
                    1
                };
                state.advance(
                    frame,
                    started,
                    Some(origin),
                    scaled_count(action.count(options.density, 1), changed),
                );
            }
            if let Some(style) = selected.lingering {
                state.linger(style, origin, options.density, frame, started);
            }
            state.update_feedback(Some(origin), Some(selected), started, frame);
        }
        Self {
            state,
            demo,
            options,
            origin,
            started,
        }
    }

    // Only the preview requests frames, and only while the effect is visible.
    fn paint(&mut self, ui: &Ui, rect: Rect) -> bool {
        let state = &mut self.state;
        let now = state.clock.now(ui.ctx());
        let elapsed = now - self.started;
        if !(0.0..SMOKE_LIFETIME).contains(&elapsed) || self.origin != rect.center() {
            return false;
        }
        let frame = ui.ctx().cumulative_frame_nr();
        let accent = theme::palette(ui.ctx()).accent;
        let mut caret = self.origin;
        let moving = self.demo == Demo::Cursor && elapsed < 0.65;
        state.advance(frame, now, None, 0);
        if self.demo == Demo::Cursor {
            let delta = ((elapsed / 0.65).min(1.0) as f32 - 0.5) * rect.width().min(270.) * 0.74;
            caret.x += delta;
            if moving {
                state.move_cursor(
                    Some(CursorSample {
                        index: (elapsed * 55.) as usize,
                        point: Some(caret),
                        galley_pos: rect.min,
                        viewport: rect,
                        frame,
                    }),
                    self.options.density,
                    now,
                );
            }
        }
        let pulse = state.feedback.filter(|p| p.alive(now));
        let feedback = pulse.map(|pulse| pulse.sample(now));
        if !moving && pulse.is_none() && state.particles.is_empty() {
            return false;
        }
        let shift = feedback.as_ref().map_or(Vec2::ZERO, |f| f.shake);
        paint_example(ui, rect, caret, shift, self.demo == Demo::Cursor);
        if let Some(feedback) = feedback {
            feedback::paint(
                ui,
                rect.intersect(ui.clip_rect()),
                self.origin,
                accent,
                feedback,
            );
        }
        if !state.particles.is_empty() {
            let time = state.clock.gpu_time(now, state.base_time);
            Renderer::for_context(ui.ctx()).submit(
                ui,
                rect.intersect(ui.clip_rect()),
                state.instances(),
                time,
                accent,
                ui.visuals().dark_mode,
            );
        }
        true
    }
}

fn canvas(ui: &mut Ui, height: f32) -> Rect {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::hover(),
    );
    ui.painter()
        .rect_filled(rect, theme::RADIUS.row, ui.visuals().extreme_bg_color);
    rect
}

fn paint_example(ui: &Ui, rect: Rect, caret: Pos2, shift: Vec2, moving: bool) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let ink = ui.visuals().text_color();
    let text = if moving {
        "The quick brown fox jumps"
    } else {
        "f(x) = x²"
    };
    let galley = painter.layout_no_wrap(text.into(), font, ink);
    let mut pos = rect.center() - galley.size() * 0.5 + shift;
    if !moving {
        pos.x -= galley.size().x * 0.5 + 2.;
    }
    painter.galley(pos, galley, ink);
    let center = caret + shift;
    let half = egui::vec2(0., 9.);
    painter.line_segment(
        [center - half, center + half],
        egui::Stroke::new(1.5, theme::palette(ui.ctx()).accent),
    );
}

pub(in crate::app) fn editor(ui: &mut Ui, options: EditorEffectSettings) {
    type Playing = Arc<Mutex<Playback>>;
    let id = ui.id().with("editor-effect-preview");
    let mut demo = ui
        .data(|data| data.get_temp::<Demo>(id))
        .unwrap_or(Demo::Edit(Action::Typing));
    let play = ui
        .horizontal_wrapped(|ui| {
            let label = ui.label("Preview action");
            egui::ComboBox::from_id_salt("effect-sample")
                .width(134.)
                .selected_text(format!("{} sample", demo.label()))
                .show_ui(ui, |ui| {
                    for value in Action::ALL
                        .map(Demo::Edit)
                        .into_iter()
                        .chain([Demo::Cursor])
                    {
                        ui.selectable_value(&mut demo, value, value.label());
                    }
                })
                .response
                .labelled_by(label.id);
            let available = match demo {
                Demo::Edit(action) => options.effect(action).enabled(),
                Demo::Cursor => true,
            };
            let play = ui.add_enabled(available, egui::Button::new("Preview effect"));
            #[cfg(all(feature = "desktop-ui-tests", target_os = "macos"))]
            crate::desktop_test::observe("settings.effects.preview", &play);
            play.clicked()
        })
        .inner;
    if ui.data(|data| data.get_temp::<Demo>(id)) != Some(demo) {
        ui.data_mut(|data| data.insert_temp(id, demo));
    }
    let rect = canvas(ui, 72.);
    if play {
        let preview = Arc::new(Mutex::new(Playback::start(ui.ctx(), demo, options, rect)));
        ui.data_mut(|data| data.insert_temp(id, preview));
    }
    let playing = ui.data(|data| data.get_temp::<Playing>(id));
    if let Some(playing) = playing {
        let mut sample = playing.lock().unwrap();
        if sample.demo == demo
            && options == sample.options
            && ui.is_rect_visible(rect)
            && sample.paint(ui, rect)
        {
            ui.ctx()
                .request_repaint_after(theme::METRICS.motion.animation_frame);
            return;
        }
        ui.data_mut(|data| data.remove::<Playing>(id));
    }
    paint_example(ui, rect, rect.center(), Vec2::ZERO, demo == Demo::Cursor);
}

pub(in crate::app) fn reveal(ui: &mut Ui, title: &str, animation: RevealAnimation) {
    let button = ui.button(format!("Preview {}", title.to_lowercase()));
    let id = button.id;
    if button.clicked() {
        ui.data_mut(|data| data.insert_temp(id, Instant::now()));
    }
    let rect = canvas(ui, 96.);
    let center = rect.center();
    ui.painter()
        .with_clip_rect(ui.clip_rect().intersect(rect))
        .text(
            center,
            egui::Align2::CENTER_CENTER,
            "E = mc²",
            egui::TextStyle::Monospace.resolve(ui.style()),
            ui.visuals().text_color(),
        );
    if let Some(start) = ui.data(|data| data.get_temp::<Instant>(id)) {
        if ui.is_rect_visible(rect)
            && super::super::reveal::paint(
                ui,
                rect,
                Rect::from_center_size(center, egui::vec2(12., 16.)),
                start.elapsed(),
                RevealAnimation {
                    enabled: true,
                    ..animation
                },
            )
        {
            ui.ctx()
                .request_repaint_after(theme::METRICS.motion.animation_frame);
        } else {
            ui.data_mut(|data| data.remove::<Instant>(id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable as _};

    #[test]
    fn replay_without_enabling_editor_effects_emits_one_isolated_burst_and_expires() {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(520., 180.))
            .build_ui(|ui| {
                clock::Clock::use_manual(ui.ctx());
                editor(ui, EditorEffectSettings::default());
            });
        harness.run();
        let draws = |h: &Harness<'_, ()>| {
            h.output()
                .shapes
                .iter()
                .filter(|s| matches!(s.shape, egui::Shape::Callback(_)))
                .count()
        };
        assert_eq!(draws(&harness), 0);
        harness.get_by_label("Preview effect").click();
        harness.step();
        harness.step();
        assert_eq!(draws(&harness), 1);
        for _ in 0..200 {
            harness.step();
        }
        assert_eq!(draws(&harness), 0);
    }
}
