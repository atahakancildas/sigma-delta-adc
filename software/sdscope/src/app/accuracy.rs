use crate::App;
use crate::files;
use crate::spectrum::{axis, parts};
use crate::state::{Kind, order_name};
use crate::theme::{Palette, medium, semibold};
use crate::widgets::*;
use eframe::egui::{self, DragValue, Grid, RichText, Ui, vec2};
use egui_plot::{HLine, Line, LineStyle, Points, Span};
use sdscope::accuracy::{Point, Summary, averaged, from_csv, summarize, to_csv};
use sdscope::bits::Order;

/// Accuracy target of the project, V.
pub const TARGET: f64 = 0.010;

pub struct View {
    pub points: Vec<Point>,
    order: Order,
    input: f64,
    reading: f64,
}

impl View {
    pub fn load(storage: Option<&dyn eframe::Storage>) -> Self {
        let points = storage.and_then(|s| s.get_string("accuracy")).map(|s| from_csv(&s)).unwrap_or_default();
        Self { points, order: Order::Second, input: 2.0, reading: 2.0 }
    }
    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        storage.set_string("accuracy", to_csv(&self.points));
    }
}

impl App {
    pub fn accuracy_tab(&mut self, ui: &mut Ui) {
        let p = Palette::of(ui);
        let sums: Vec<(Order, Summary)> = [Order::Second, Order::First]
            .into_iter()
            .filter_map(|o| Some((o, summarize(&self.accuracy.points, o)?)))
            .collect();
        let head = match sums.first() {
            None => "Compare the display with a multimeter".to_string(),
            Some((o, s)) => format!(
                "{} is off by at most {:.0} mV, {} the ±{:.0} mV target",
                order_name(*o),
                s.worst.abs() * 1e3,
                if s.worst.abs() <= TARGET + 1e-9 { "inside" } else { "outside" },
                TARGET * 1e3
            ),
        };
        ui.label(RichText::new(head).font(semibold(22.0)));
        ui.add_space(8.0);
        let h = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.allocate_ui(vec2(360.0, h), |ui| {
                card(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    self.point_table(ui);
                });
            });
            ui.vertical(|ui| {
                if !sums.is_empty() {
                    card(ui, |ui| {
                        ui.set_width(ui.available_width());
                        summary_table(ui, &sums);
                    });
                    ui.add_space(4.0);
                }
                card(ui, |ui| {
                    title(ui, "Reading minus multimeter");
                    let pts = self.accuracy.points.clone();
                    plot(ui, "accuracy")
                        .height(ui.available_height())
                        .default_x_bounds(0.0, 5.0)
                        .include_y(-0.015e3)
                        .include_y(0.015e3)
                        .x_axis_label(axis("Input, multimeter (V)", p))
                        .y_axis_label(axis("Error (mV)", p))
                        .label_formatter(|h| {
                            let (n, q) = parts(h);
                            Some(format!("{n}{:.3} V\n{} mV", q.x, signed(q.y, 1)))
                        })
                        .show(ui, |ui| {
                            let t = TARGET * 1e3;
                            ui.span(Span::new("", -t..=t).axis(egui_plot::Axis::Y).fill(p.good.gamma_multiply(0.12)).border_width(0.0));
                            ui.hline(HLine::new("", 0.0).color(p.ink2).width(1.0).allow_hover(false));
                            ui.text(
                                egui_plot::Text::new("", [ui.plot_bounds().max()[0], t].into(), RichText::new("Target ±10 mV ").size(12.0).color(p.ink2))
                                    .anchor(egui::Align2::RIGHT_BOTTOM)
                                    .allow_hover(false),
                            );
                            for o in [Order::Second, Order::First] {
                                let mut v: Vec<(f64, f64)> =
                                    pts.iter().filter(|q| q.order == o).map(|q| (q.input, (q.reading - q.input) * 1e3)).collect();
                                v.sort_by(|a, b| a.0.total_cmp(&b.0));
                                let line: Vec<[f64; 2]> = averaged(&v).into_iter().map(Into::into).collect();
                                let v: Vec<[f64; 2]> = v.into_iter().map(Into::into).collect();
                                ui.line(Line::new(order_name(o), line).color(p.order(o)).width(1.4).style(LineStyle::Solid).allow_hover(false));
                                ui.points(Points::new(order_name(o), v.clone()).color(p.panel).radius(7.0).allow_hover(false));
                                ui.points(Points::new(order_name(o), v).color(p.order(o)).radius(5.0));
                            }
                        });
                });
            });
        });
    }

    fn point_table(&mut self, ui: &mut Ui) {
        let p = Palette::of(ui);
        title(ui, "Measurements");
        note(ui, "Set an input voltage, measure it at the input terminal with the multimeter, and type both numbers.");
        ui.add_space(4.0);
        let v = &mut self.accuracy;
        segmented(ui, &mut v.order, &[(Order::Second, "Second order"), (Order::First, "First order")]);
        let field = |ui: &mut Ui, name: &str, x: &mut f64| {
            ui.vertical(|ui| {
                note(ui, name);
                ui.add_sized(vec2(110.0, 30.0), DragValue::new(x).range(0.0..=5.0).speed(0.001).fixed_decimals(3).suffix(" V"));
            });
        };
        ui.horizontal(|ui| {
            field(ui, "Multimeter", &mut v.input);
            field(ui, "Board display", &mut v.reading);
            ui.vertical(|ui| {
                note(ui, "");
                if primary(ui, "Add").clicked() {
                    v.points.push(Point { order: v.order, input: v.input, reading: v.reading });
                }
            });
        });
        let measured = self.tracks[crate::state::slot(v.order)].get(Kind::Measured).filter(|d| d.a.sine.is_none());
        if let Some(d) = measured {
            if ui.button(format!("Use the capture's average, {:.3} V", d.a.mean)).clicked() {
                v.reading = d.a.mean;
            }
        }
        ui.add_space(8.0);
        ui.separator();
        let mut remove = None;
        egui::ScrollArea::vertical().max_height((ui.available_height() - 44.0).max(60.0)).auto_shrink([false, false]).show(ui, |ui| {
            if v.points.is_empty() {
                note(ui, "No measurements yet. Five points between 0.75 V and 4.25 V make a good curve.");
                return;
            }
            Grid::new("points").num_columns(5).spacing(vec2(18.0, 6.0)).show(ui, |ui| {
                for h in ["", "Input", "Reading", "Error", ""] {
                    ui.label(RichText::new(h).size(12.5).color(p.ink2));
                }
                ui.end_row();
                for (i, q) in v.points.iter().enumerate() {
                    swatch(ui, p.order(q.order), false);
                    ui.label(format!("{:.3} V", q.input));
                    ui.label(format!("{:.3} V", q.reading));
                    ui.label(format!("{} mV", signed((q.reading - q.input) * 1e3, 0)));
                    if ui.small_button("Remove").clicked() {
                        remove = Some(i);
                    }
                    ui.end_row();
                }
            });
        });
        if let Some(i) = remove {
            v.points.remove(i);
        }
        let mut open = false;
        ui.horizontal(|ui| {
            if ui.button("Open CSV…").clicked() {
                open = true;
            }
            if ui.add_enabled(!v.points.is_empty(), egui::Button::new("Save CSV…")).clicked() {
                if let Some(r) = files::save("accuracy.csv", to_csv(&v.points).as_bytes()) {
                    self.message = files::message(r);
                }
            }
        });
        if open {
            self.pick_file(ui.ctx(), files::Use::Points);
        }
    }
}

/// Number with its sign, using a real minus.
fn signed(x: f64, digits: usize) -> String {
    format!("{x:+.digits$}").replace('-', "\u{2212}")
}

fn summary_table(ui: &mut Ui, sums: &[(Order, Summary)]) {
    let p = Palette::of(ui);
    // A narrow window gets smaller numbers and no count; the table on the left shows the points.
    let wide = ui.available_width() > 590.0;
    let (gap, size, columns) = if wide { (20.0, 17.0, 6) } else { (12.0, 14.5, 5) };
    Grid::new("accuracy-summary").num_columns(columns).spacing(vec2(gap, 7.0)).show(ui, |ui| {
        for h in &["", "Largest error", "Offset", "Gain error", "Nonlinearity", "Points"][..columns] {
            ui.label(RichText::new(*h).size(12.5).color(p.ink2));
        }
        ui.end_row();
        for (o, s) in sums {
            ui.horizontal(|ui| {
                swatch(ui, p.order(*o), false);
                ui.label(order_name(*o));
            });
            let big = |ui: &mut Ui, t: String| ui.label(RichText::new(t).font(medium(size)));
            big(ui, format!("{} mV at {:.2} V", signed(s.worst * 1e3, 0), s.worst_at));
            if s.count >= 3 {
                big(ui, format!("{} mV", signed(s.offset * 1e3, 1)));
                big(ui, format!("{} %", signed(s.gain * 100.0, 2)));
                big(ui, format!("{:.1} mV", s.inl * 1e3));
            } else {
                for _ in 0..3 {
                    ui.label("–").on_hover_text("Needs at least three points");
                }
            }
            if wide {
                ui.label(s.count.to_string());
            }
            ui.end_row();
        }
    });
}
