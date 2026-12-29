use crate::App;
use crate::files;
use crate::spectrum::{axis, parts};
use crate::state::{Kind, order_name, slot};
use crate::theme::{Palette, semibold};
use crate::widgets::*;
use eframe::egui::{self, Color32, DragValue, RichText, Slider, Ui, vec2};
use egui_plot::{HLine, Line, LineStyle, PlotPoints};
use sdscope::bits::Order;
use sdscope::{capture, sim};

/// One labelled slider. `scale` converts the shown unit to SI.
fn param(ui: &mut Ui, name: &str, hint: &str, v: &mut f64, scale: f64, range: std::ops::RangeInclusive<f64>, unit: &str, digits: usize) {
    let mut x = *v / scale;
    let step = 10f64.powi(-(digits as i32));
    ui.horizontal(|ui| {
        ui.label(RichText::new(name).size(13.5)).on_hover_text(hint);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let d = DragValue::new(&mut x).range(range.clone()).speed(step).suffix(format!(" {unit}")).max_decimals(digits);
            if ui.add_sized(vec2(84.0, 24.0), d).changed() {
                *v = x * scale;
            }
        });
    });
    ui.scope(|ui| {
    ui.spacing_mut().slider_width = ui.available_width();
    ui.spacing_mut().interact_size.y = 18.0;
    if ui.add(Slider::new(&mut x, range).show_value(false).step_by(step)).changed() {
        *v = x * scale;
    }
    });
}

impl App {
    pub fn simulator_tab(&mut self, ui: &mut Ui) {
        let before = self.sim;
        let h = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.allocate_ui(vec2(300.0, h), |ui| {
                card(ui, |ui| {
                    ui.set_min_height(ui.available_height());
                    self.controls(ui);
                });
            });
            ui.vertical(|ui| self.sim_charts(ui));
        });
        if self.sim != before {
            self.sim_version += 1;
        }
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            title(ui, "Part values");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Board values").on_hover_text("Back to the values on the schematic").clicked() {
                    self.sim = sim::Params { order: self.sim.order, ..Default::default() };
                }
            });
        });
        segmented(ui, &mut self.sim.order, &[(Order::Second, "Second order"), (Order::First, "First order")]);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.set_width(ui.available_width() - 10.0);
            let s = &mut self.sim;
            group(ui, "Input");
            param(ui, "Level", "DC level at the input terminal", &mut s.vin_dc, 1.0, 0.0..=5.0, "V", 2);
            param(ui, "Sine amplitude", "Peak, not peak-to-peak. Zero gives a constant input.", &mut s.vin_amp, 1.0, 0.0..=2.5, "V", 2);
            param(ui, "Sine frequency", "", &mut s.vin_hz, 1.0, 5.0..=200.0, "Hz", 0);
            group(ui, "Integrators");
            param(ui, "R1, input", "9.1 kΩ plus the 2 kΩ trimmer", &mut s.r1, 1e3, 9.1..=11.1, "kΩ", 2);
            param(ui, "R2, outer feedback", "From Q̄ in second order, from Q in first", &mut s.r2, 1e3, 5.0..=20.0, "kΩ", 1);
            param(ui, "R3, coupling", "Integrator 1 into integrator 2", &mut s.r3, 1e3, 5.0..=20.0, "kΩ", 1);
            param(ui, "R4, inner feedback", "Sets the stability of the second-order loop", &mut s.r4, 1e3, 10.0..=60.0, "kΩ", 1);
            param(ui, "C1", "Integrator 1", &mut s.c1, 1e-9, 1.0..=33.0, "nF", 1);
            param(ui, "C2", "Integrator 2", &mut s.c2, 1e-9, 1.0..=33.0, "nF", 1);
            group(ui, "555 clock");
            param(ui, "Timing resistor", "R_B, between pins 7 and 6", &mut s.rb, 1e3, 3.0..=40.0, "kΩ", 1);
            param(ui, "Timing capacitor", "", &mut s.ct, 1e-9, 0.2..=4.7, "nF", 2);
            note(ui, format!("Clock {:.1} kHz", s.fclk() / 1e3));
            group(ui, "Imperfections");
            param(ui, "Input noise", "Random, per clock", &mut s.input_noise, 1e-3, 0.0..=50.0, "mV", 1);
            param(ui, "50 Hz pickup", "Peak", &mut s.hum, 1e-3, 0.0..=50.0, "mV", 1);
            param(ui, "Comparator noise", "The loop pushes this away like quantization noise", &mut s.comp_noise, 1e-3, 0.0..=100.0, "mV", 1);
            param(ui, "Clock jitter", "", &mut s.jitter, 1e-2, 0.0..=5.0, "%", 1);
            ui.add_space(12.0);
            if ui.button("Save as capture…").on_hover_text("A .sr file like the ones the logic analyzer makes").clicked() {
                self.save_sim();
            }
        });
    }

    fn save_sim(&mut self) {
        let o = self.sim.order;
        let Some(run) = self.tracks[slot(o)].run.clone() else { return };
        let name = if o == Order::Second { "simulated_second.sr" } else { "simulated_first.sr" };
        let mut data = std::io::Cursor::new(Vec::new());
        let written = capture::write_sr(&mut data, 1e6, &["D0"], &sim::sample(&run.bits, 1e6, false));
        let saved = match written {
            Ok(()) => files::save(name, data.get_ref()),
            Err(e) => Some(Err(e)),
        };
        if let Some(r) = saved {
            self.message = files::message(r);
        }
    }

    fn sim_charts(&mut self, ui: &mut Ui) {
        let p = Palette::of(ui);
        let i = slot(self.sim.order);
        let Some(run) = self.tracks[i].run.clone() else {
            ui.spinner();
            return;
        };
        let second = self.sim.order == Order::Second;
        let mean = self.tracks[i].simulated.as_ref().map_or(0.0, |d| d.a.mean);
        let name = order_name(self.sim.order);
        let head = if run.clipped > 0.001 {
            format!("{name}: an integrator hits its limit in {:.1} % of clocks", run.clipped * 100.0)
        } else if (mean - self.sim.vin_dc).abs() > 0.05 && self.sim.vin_amp < 1e-9 {
            format!("{name}: stable, but reads {mean:.3} V")
        } else {
            format!("{name}: stable, both integrators stay inside their range")
        };
        let head = if second { head } else { head.replace("both integrators stay inside their range", "the integrator stays inside its range") };
        ui.label(RichText::new(head).font(semibold(22.0)));
        ui.add_space(4.0);
        let full = ui.available_height();
        ui.allocate_ui(vec2(ui.available_width(), full * 0.46), |ui| {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    title(ui, "Integrator outputs");
                    let (a, b) = colors(ui);
                    swatch(ui, a, false);
                    note(ui, format!("Integrator 1, {:.2}–{:.2} V", run.int1_range.0, run.int1_range.1));
                    if second {
                        swatch(ui, b, false);
                        note(ui, format!("Integrator 2, {:.2}–{:.2} V", run.int2_range.0, run.int2_range.1));
                    }
                });
                let (a, b) = colors(ui);
                let (lo, hi) = self.sim.swing;
                let line = |v: &[f64]| -> Vec<[f64; 2]> { run.trace.t.iter().zip(v).map(|(t, y)| [t * 1e3, *y]).collect() };
                let (l1, l2) = (line(&run.trace.int1), line(&run.trace.int2));
                plot(ui, "integrators")
                    .height(ui.available_height())
                    .default_x_bounds(0.0, 1.5)
                    .include_y(0.0)
                    .include_y(hi + 0.7)
                    .x_axis_label(axis("Time (ms)", p))
                    .y_axis_label(axis("Output (V)", p))
                    .label_formatter(|h| {
                        let (n, q) = parts(h);
                        Some(format!("{n}{:.3} ms\n{:.2} V", q.x, q.y))
                    })
                    .show(ui, |ui| {
                        ui.hline(HLine::new("", hi).color(p.ink2).width(1.2).style(LineStyle::Dashed { length: 6.0 }).allow_hover(false));
                        ui.hline(HLine::new("", lo).color(p.ink2).width(1.2).style(LineStyle::Dashed { length: 6.0 }).allow_hover(false));
                        let x = ui.plot_bounds().min()[0];
                        ui.text(
                            egui_plot::Text::new("", [x, hi].into(), RichText::new(format!(" LM358 limit, {hi} V")).size(12.0).color(p.ink2))
                                .anchor(egui::Align2::LEFT_BOTTOM)
                                .allow_hover(false),
                        );
                        if second {
                            ui.line(Line::new("Integrator 2", PlotPoints::from(l2)).color(b).width(1.8));
                        }
                        ui.line(Line::new("Integrator 1", PlotPoints::from(l1)).color(a).width(1.8));
                    });
            });
        });
        ui.add_space(4.0);
        let rows: Vec<_> = [Order::Second, Order::First]
            .into_iter()
            .flat_map(|o| [(o, Kind::Measured), (o, Kind::Simulated)])
            .filter_map(|(o, k)| self.tracks[slot(o)].shown(k).map(|d| (o, k, d.clone())))
            .collect();
        let (w, h) = (ui.available_width(), ui.available_height());
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.allocate_ui(vec2((w - 12.0) * 0.6, h), |ui| card(ui, |ui| self.spectrum_chart(ui, &rows)));
            ui.allocate_ui(vec2(ui.available_width(), h), |ui| card(ui, |ui| self.enob_chart(ui, &rows)));
        });
    }
}

fn group(ui: &mut Ui, name: &str) {
    ui.add_space(10.0);
    let c = Palette::of(ui).ink2;
    ui.label(RichText::new(name).font(crate::theme::medium(13.0)).color(c));
}

/// Aqua and violet: the integrators are not orders, so they do not borrow the order colors.
fn colors(ui: &Ui) -> (Color32, Color32) {
    if ui.visuals().dark_mode {
        (Color32::from_rgb(0x00, 0xa8, 0x88), Color32::from_rgb(0x98, 0x87, 0xef))
    } else {
        (Color32::from_rgb(0x00, 0x9a, 0x7c), Color32::from_rgb(0x6a, 0x4c, 0xe2))
    }
}
