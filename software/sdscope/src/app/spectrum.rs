use crate::state::{Data, Kind, order_name, slot};
use crate::theme::{Palette, medium, semibold};
use crate::widgets::*;
use crate::App;
use eframe::egui::{self, Color32, Grid, RichText, Ui, vec2};
use egui_plot::{GridMark, HoverPosition, Line, LineStyle, PlotPoints, Points};
use sdscope::export::Origin;
use sdscope::bits::Order;
use sdscope::dsp::{OSRS, theory_bits};
use std::sync::Arc;

pub struct View {
    raw: bool,
    fit: bool,
    theory: bool,
}

impl Default for View {
    fn default() -> Self {
        Self { raw: true, fit: true, theory: true }
    }
}

impl App {
    pub fn visible(&self) -> Vec<(Order, Kind, Arc<Data>)> {
        let mut v = Vec::new();
        for order in [Order::Second, Order::First] {
            for kind in [Kind::Measured, Kind::Simulated] {
                if let Some(d) = self.tracks[slot(order)].shown(kind) {
                    v.push((order, kind, d.clone()));
                }
            }
        }
        v
    }

    /// One sentence with the main result; measured data wins over simulated.
    fn finding(&self) -> String {
        if self.tracks.iter().filter_map(|t| t.get(Kind::Measured)).any(|d| d.a.overloaded()) {
            return "The input left the converter's range, so this capture can't be judged".into();
        }
        for kind in [Kind::Measured, Kind::Simulated] {
            let get = |o: Order| self.tracks[slot(o)].get(kind).and_then(|d| Some((d.a.shaping?.slope, d.origin() == Origin::Board)));
            match (get(Order::Second), get(Order::First)) {
                (Some(s), Some(f)) => {
                    let lead = if s.1 && f.1 { "Second" } else { "In simulation, second" };
                    return format!("{lead} order pushes noise away at {:.0} dB/decade, first order at {:.0}", s.0, f.0);
                }
                (Some(x), None) | (None, Some(x)) if x.1 => return format!("Measured noise rises {:.0} dB/decade", x.0),
                _ => {}
            }
        }
        "Reading the bitstream…".into()
    }

    pub fn spectrum_tab(&mut self, ui: &mut Ui) {
        let rows = self.visible();
        ui.label(RichText::new(self.finding()).font(semibold(22.0)));
        ui.add_space(8.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            results_table(ui, &rows);
        });
        ui.add_space(8.0);
        let (h, w) = (ui.available_height(), ui.available_width());
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.allocate_ui(vec2((w - 12.0) * 0.63, h), |ui| {
                card(ui, |ui| self.spectrum_chart(ui, &rows));
            });
            ui.allocate_ui(vec2(ui.available_width(), h), |ui| {
                card(ui, |ui| self.enob_chart(ui, &rows));
            });
        });
    }

    pub fn spectrum_chart(&mut self, ui: &mut Ui, rows: &[(Order, Kind, Arc<Data>)]) {
        let p = Palette::of(ui);
        ui.horizontal(|ui| {
            let wide = ui.available_width() > 420.0;
            title(ui, if wide { "Noise spectrum of the bitstream" } else { "Noise spectrum" });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.checkbox(&mut self.spectrum.fit, "Slope fit");
                ui.checkbox(&mut self.spectrum.raw, "Raw FFT");
            });
        });
        let end = rows.iter().map(|r| r.2.a.fclk / 2.0).fold(sdscope::DESIGN_CLOCK / 2.0, f64::max).log10();
        let (raw, fit) = (self.spectrum.raw, self.spectrum.fit);
        plot(ui, "spectrum")
            .include_x(end)
            .height(ui.available_height())
            .default_x_bounds(5f64.log10(), end)
            .x_grid_spacer(log_grid)
            .x_axis_formatter(log_label)
            .x_axis_label(axis("Frequency (Hz)", p))
            .y_axis_label(axis("Noise density (dB re 1 V²/Hz)", p))
            .label_formatter(|h| {
                let (name, q) = parts(h);
                Some(format!("{name}{} Hz\n{:.1} dB", hertz(10f64.powf(q.x)), q.y))
            })
            .show(ui, |ui| {
                if raw {
                    for (o, k, d) in rows {
                        let a = if *k == Kind::Measured { 0.38 } else { 0.16 };
                        ui.line(
                            Line::new("raw", PlotPoints::Owned(d.raw.clone()))
                                .color(p.order(*o).gamma_multiply(a))
                                .width(1.0)
                                .allow_hover(false),
                        );
                    }
                }
                for (o, k, d) in rows {
                    ui.line(
                        Line::new(label(*o, d), PlotPoints::Owned(d.smooth.clone()))
                            .color(p.order(*o))
                            .width(2.2)
                            .style(style(*k == Kind::Simulated)),
                    );
                }
                if fit {
                    for (o, k, d) in rows {
                        // One fit per order: the measured one when there is one.
                        if *k == Kind::Simulated && rows.iter().any(|r| r.0 == *o && r.1 == Kind::Measured) {
                            continue;
                        }
                        if let Some(s) = d.a.shaping {
                            let at = |f: f64| [f.log10(), s.slope * f.log10() + s.at_1hz];
                            ui.line(
                                Line::new("Slope fit", vec![at(s.band.0), at(s.band.1)])
                                    .color(p.ink)
                                    .width(1.6)
                                    .style(LineStyle::Dotted { spacing: 6.0 })
                                    .allow_hover(false),
                            );
                        }
                    }
                }
            });
    }

    pub fn enob_chart(&mut self, ui: &mut Ui, rows: &[(Order, Kind, Arc<Data>)]) {
        let p = Palette::of(ui);
        ui.horizontal(|ui| {
            title(ui, if ui.available_width() > 290.0 { "Effective bits, sinc³ filter" } else { "Effective bits" });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.checkbox(&mut self.spectrum.theory, "Theory").on_hover_text("Dotted: white quantization noise shaped by an ideal loop, through the same filter");
            });
        });
        let theory = self.spectrum.theory;
        let ground = p.panel;
        plot(ui, "enob")
            .height(ui.available_height())
            .default_x_bounds(3.8, 8.2)
            .x_grid_spacer(|i| {
                (i.bounds.0.ceil() as i32..=i.bounds.1.floor() as i32)
                    .map(|v| GridMark { value: v as f64, step_size: 1.0 })
                    .collect()
            })
            .custom_x_axes(vec![
                egui_plot::AxisHints::new_x()
                    .formatter(|m, _| format!("{:.0}", m.value.exp2()))
                    .label(axis("Oversampling ratio (OSR)", p))
                    .label_spacing(egui::Rangef::new(24.0, 30.0)),
            ])
            .y_axis_label(axis("Effective bits, 5 V full scale", p))
            .label_formatter(|h| {
                let (name, q) = parts(h);
                Some(format!("{name}OSR {:.0}\n{:.1} bits", q.x.exp2(), q.y))
            })
            .show(ui, |ui| {
                if theory {
                    for o in [Order::Second, Order::First] {
                        let pts: Vec<[f64; 2]> = OSRS
                            .iter()
                            .map(|osr| [(*osr as f64).log2(), theory_bits(o == Order::Second, *osr)])
                            .collect();
                        ui.line(
                            Line::new(format!("{}, theory", order_name(o)), pts)
                                .color(p.order(o).gamma_multiply(0.7))
                                .width(1.4)
                                .style(LineStyle::Dotted { spacing: 5.0 }),
                        );
                    }
                }
                for (o, k, d) in rows {
                    let pts: Vec<[f64; 2]> = OSRS
                        .iter()
                        .zip(&d.a.enob)
                        .filter(|(_, b)| b.is_finite())
                        .map(|(o, b)| [(*o as f64).log2(), *b])
                        .collect();
                    let name = label(*o, d);
                    ui.line(Line::new(name.clone(), pts.clone()).color(p.order(*o)).width(2.2).style(style(*k == Kind::Simulated)));
                    ui.points(Points::new(name.clone(), pts.clone()).color(ground).radius(6.0).allow_hover(false));
                    ui.points(Points::new(name, pts).color(p.order(*o)).radius(4.2));
                }
            });
    }
}

pub fn axis(text: &str, p: Palette) -> RichText {
    RichText::new(text).size(13.0).color(p.ink2)
}

pub fn label(o: Order, d: &Data) -> String {
    format!("{}, {}", order_name(o), d.origin().name())
}

/// Name line (when near a curve) and position for a plot tooltip.
pub fn parts(h: &HoverPosition<'_>) -> (String, egui_plot::PlotPoint) {
    match h {
        HoverPosition::NearDataPoint { plot_name, position, .. } if !plot_name.is_empty() => {
            (format!("{plot_name}\n"), *position)
        }
        HoverPosition::NearDataPoint { position, .. } | HoverPosition::Elsewhere { position } => {
            (String::new(), *position)
        }
    }
}

fn results_table(ui: &mut Ui, rows: &[(Order, Kind, Arc<Data>)]) {
    let p = Palette::of(ui);
    if rows.is_empty() {
        note(ui, "Nothing to show. Tick a source on the left, or drop a capture here.");
        return;
    }
    // A narrow window drops the last columns; the sidebar and the Signal tab show them too.
    let room = ui.available_width();
    let columns = if room > 930.0 { 7 } else if room > 720.0 { 5 } else { 4 };
    Grid::new("results").num_columns(columns).spacing(vec2(26.0, 7.0)).show(ui, |ui| {
        for h in &["", "Noise slope", "Bits at OSR 64", "Bits at OSR 256", "Average", "Clock", "Input"][..columns] {
            ui.label(RichText::new(*h).size(12.5).color(p.ink2));
        }
        ui.end_row();
        for (o, k, d) in rows {
            ui.horizontal(|ui| {
                swatch(ui, p.order(*o), *k == Kind::Simulated);
                ui.label(label(*o, d));
            });
            let ideal = if *o == Order::Second { 40 } else { 20 };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                big(ui, d.a.shaping.map_or("–".into(), |s| format!("{:.1}", s.slope)), p.ink);
                note(ui, format!("dB/decade (theory {ideal})"));
            });
            for i in [2, 4] {
                big(ui, format!("{:.1}", d.a.enob[i]), p.ink);
            }
            if columns > 4 {
                ui.label(format!("{:.3} V", d.a.mean));
            }
            if columns > 5 {
                ui.label(format!("{:.2} kHz", d.a.fclk / 1e3));
                ui.label(d.a.sine.map_or("constant".into(), |f| format!("{f:.1} Hz sine")));
            }
            ui.end_row();
        }
    });
}

fn big(ui: &mut Ui, text: String, c: Color32) {
    ui.label(RichText::new(text).font(medium(17.0)).color(c));
}
