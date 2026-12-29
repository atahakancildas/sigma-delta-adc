use crate::App;
use crate::spectrum::{axis, label, parts};
use crate::state::Data;
use crate::theme::{Palette, semibold};
use crate::widgets::*;
use eframe::egui::{self, Align2, FontId, Pos2, RichText, Sense, Stroke, Ui, pos2, vec2};
use egui_plot::{Line, LineStyle, PlotPoint, PlotPoints, VLine};
use sdscope::dsp::{self, Fit};
use sdscope::{FULL_SCALE, WINDOW};
use std::sync::Arc;

pub struct View {
    osr: usize,
    display: bool,
    /// Time under the cursor, whose bits are shown.
    at: f64,
    /// Forces the time axis back to its start view.
    fresh: bool,
    cache: Option<(usize, usize, Rebuilt)>,
}

struct Rebuilt {
    y: Vec<PlotPoint>,
    fit_line: Vec<PlotPoint>,
    error: Vec<PlotPoint>,
    readings: Vec<PlotPoint>,
    fit: Fit,
    end: f64,
}

impl Default for View {
    fn default() -> Self {
        Self { osr: 64, display: false, at: 0.02, fresh: true, cache: None }
    }
}

impl View {
    pub fn reset(&mut self) {
        self.cache = None;
        self.fresh = true;
        self.at = 0.02;
    }

    fn rebuild(&mut self, d: &Arc<Data>) {
        let key = Arc::as_ptr(d) as usize;
        if self.cache.as_ref().is_some_and(|c| c.0 == key && c.1 == self.osr) {
            return;
        }
        let t0 = d.bits.t[0];
        let (t, y) = dsp::sinc3(&d.volts, &d.bits.t, self.osr);
        let fit = dsp::fit_at(&t, &y, d.a.sine);
        let pt = |t: &f64, y: f64| PlotPoint::new(t - t0, y);
        let mut readings = Vec::new();
        for (i, r) in d.a.readings.iter().enumerate() {
            let v = *r as f64 * FULL_SCALE / WINDOW as f64;
            readings.push(pt(&d.bits.t[i * WINDOW], v));
            readings.push(pt(&d.bits.t[((i + 1) * WINDOW).min(d.bits.t.len() - 1)], v));
        }
        self.cache = Some((
            key,
            self.osr,
            Rebuilt {
                fit_line: t.iter().map(|t| pt(t, fit.at(*t))).collect(),
                error: t.iter().zip(&y).map(|(t, y)| pt(t, (y - fit.at(*t)) * 1e3)).collect(),
                y: t.iter().zip(&y).map(|(t, y)| pt(t, *y)).collect(),
                end: t.last().map_or(1.0, |t| t - t0),
                readings,
                fit,
            },
        ));
    }
}

impl App {
    pub fn signal_tab(&mut self, ui: &mut Ui) {
        let p = Palette::of(ui);
        let Some(d) = self.track(self.pick).cloned() else {
            ui.label(RichText::new("No bitstream selected").font(semibold(22.0)));
            note(ui, "Click a source on the left.");
            return;
        };
        self.signal.rebuild(&d);
        let Some((_, _, r)) = &self.signal.cache else { return };
        if r.y.len() < 16 {
            note(ui, "This capture is too short for the chosen filter.");
            return;
        }
        let color = p.order(self.pick.order);
        let f = r.fit;
        let head = match f.freq {
            Some(hz) => format!(
                "The bits rebuild a {hz:.2} Hz sine: {:.3} V ± {:.3} V",
                f.offset,
                f.amplitude() / dsp::sinc3_gain(hz, self.signal.osr, d.a.fclk)
            ),
            None => format!("The bits average {:.4} V", f.offset),
        };
        ui.label(RichText::new(head).font(semibold(22.0)));
        ui.add_space(8.0);
        let v = &mut self.signal;
        let Some((_, _, r)) = &v.cache else { return };

        let bits_h = 132.0;
        let free = ui.available_height() - bits_h - 24.0;
        let link = egui::Id::unique("signal-time");
        let (y, fit_line, readings, error, end) = (&r.y, &r.fit_line, &r.readings, &r.error, r.end);
        let start_view = if f.freq.is_some() { 0.2f64.min(end) } else { end };
        let mut osr = v.osr;
        let mut hover = None;
        let at = v.at;
        let display = v.display;
        let fresh = v.fresh;
        ui.allocate_ui(vec2(ui.available_width(), free * 0.62), |ui| {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    title(ui, "Rebuilt input");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        segmented(ui, &mut osr, &[(1024, "1024"), (256, "256"), (64, "64")]);
                        note(ui, "sinc³ filter at OSR");
                        ui.add_space(10.0);
                        ui.checkbox(&mut v.display, "Board display");
                    });
                });
                plot(ui, "rebuilt")
                    .height(ui.available_height())
                    .link_axis(link, [true, false])
                    .default_x_bounds(0.0, start_view)
                    .y_axis_label(axis("Input (V)", p))
                    .y_axis_min_width(46.0)
                    .label_formatter(|h| {
                        let (n, q) = parts(h);
                        Some(format!("{n}{:.4} s\n{:.4} V", q.x, q.y))
                    })
                    .show(ui, |ui| {
                        if fresh {
                            ui.set_plot_bounds_x(0.0..=start_view);
                        }
                        if display {
                            ui.line(Line::new("Board display (5000 clocks)", PlotPoints::Owned(readings.clone())).color(p.ink2).width(1.6));
                        }
                        ui.line(Line::new("Rebuilt from the bits", PlotPoints::Owned(y.clone())).color(color).width(2.0));
                        ui.line(Line::new("Best fit", PlotPoints::Owned(fit_line.clone())).color(p.ink).width(1.2).style(LineStyle::Dotted { spacing: 6.0 }).allow_hover(false));
                        ui.vline(VLine::new("", at).color(p.ink2).width(1.0).allow_hover(false));
                        if let Some(q) = ui.pointer_coordinate().filter(|_| ui.response().hovered()) {
                            hover = Some(q.x);
                        }
                    });
            });
        });
        ui.add_space(4.0);
        ui.allocate_ui(vec2(ui.available_width(), free * 0.38), |ui| {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    title(ui, "Error after removing the best fit");
                    note(ui, format!(
                        "{:.2} mV rms, {:.1} effective bits",
                        f.rms * 1e3,
                        dsp::effective_bits(f.rms, FULL_SCALE)
                    ));
                });
                let room = 1.4 * error.iter().fold(0.0, |m: f64, q| m.max(q.y.abs()));
                plot(ui, "error")
                    .height(ui.available_height())
                    .include_y(-room)
                    .include_y(room)
                    .link_axis(link, [true, false])
                    .x_axis_label(axis("Time (s)", p))
                    .y_axis_label(axis("Error (mV)", p))
                    .y_grid_spacer(|i| ticks(i, 4.0))
                    .y_axis_min_width(46.0)
                    .label_formatter(|h| {
                        let (_, q) = parts(h);
                        Some(format!("{:.4} s\n{:.2} mV", q.x, q.y))
                    })
                    .show(ui, |ui| {
                        if fresh {
                            ui.set_plot_bounds_x(0.0..=start_view);
                        }
                        ui.line(Line::new("error", PlotPoints::Owned(error.clone())).color(color).width(1.4));
                    });
            });
        });
        v.osr = osr;
        v.fresh = false;
        if let Some(x) = hover {
            v.at = x.clamp(0.0, end);
        }
        ui.add_space(4.0);
        let one = self.pick.order == sdscope::bits::Order::Second;
        card(ui, |ui| bit_strip(ui, &d, v.at, one, color, &label(self.pick.order, &d)));
    }
}

/// The bits around one instant, as a logic trace, with their average.
fn bit_strip(ui: &mut Ui, d: &Data, at: f64, one: bool, color: egui::Color32, name: &str) {
    let p = Palette::of(ui);
    const N: usize = 96;
    let t = d.bits.t[0] + at;
    let mid = d.bits.t.partition_point(|x| *x < t);
    let start = mid.saturating_sub(N / 2).min(d.bits.q.len().saturating_sub(N));
    let bits: Vec<bool> = d.bits.q[start..(start + N).min(d.bits.q.len())].iter().map(|b| *b == one).collect();
    let ones = bits.iter().filter(|b| **b).count();
    ui.horizontal(|ui| {
        title(ui, &format!("{} bits around {:.4} s", bits.len(), at));
        note(ui, format!(
            "{ones} ones out of {} = {:.2} V, {}. Move over a chart to look elsewhere.",
            bits.len(),
            FULL_SCALE * ones as f64 / bits.len() as f64,
            name.to_lowercase()
        ));
    });
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ui.available_height().max(52.0)), Sense::hover());
    let left = r.left() + 46.0;
    let w = (r.right() - left) / bits.len() as f32;
    let (hi, lo) = (r.top() + 6.0, r.bottom() - 6.0);
    let paint = ui.painter();
    for (y, s) in [(hi, "5 V"), (lo, "0 V")] {
        paint.text(pos2(left - 10.0, y), Align2::RIGHT_CENTER, s, FontId::proportional(12.0), p.ink2);
    }
    let mut line: Vec<Pos2> = Vec::with_capacity(bits.len() * 2);
    for (i, b) in bits.iter().enumerate() {
        let (x, y) = (left + i as f32 * w, if *b { hi } else { lo });
        if *b {
            paint.rect_filled(
                egui::Rect::from_min_max(pos2(x, hi), pos2(x + w, lo)),
                0.0,
                color.gamma_multiply(0.18),
            );
        }
        if line.last().is_none_or(|l| l.y != y) {
            line.push(pos2(x, y));
        }
        if bits.get(i + 1) != Some(b) {
            line.push(pos2(x + w, y));
        }
    }
    paint.line(line, Stroke::new(1.8, color));
}
