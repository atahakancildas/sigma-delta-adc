use crate::theme::{Palette, medium, semibold};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Margin, Pos2, Rect, Response,
    RichText, Sense, Shape, Stroke, Ui, pos2, vec2,
};
use egui_plot::{GridInput, GridMark, LineStyle, Plot};

/// White (or dark) surface that holds one chart or one group of controls.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = Palette::of(ui);
    Frame::new()
        .fill(p.panel)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| ui.vertical(add).inner)
        .inner
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(medium(15.0)));
}

pub fn note(ui: &mut Ui, text: impl Into<String>) {
    let c = Palette::of(ui).ink2;
    ui.label(RichText::new(text).size(13.0).color(c));
}

pub fn warning(ui: &mut Ui, text: &str) {
    let p = Palette::of(ui);
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(14.0, 18.0), Sense::hover());
        let c = r.center();
        ui.painter().add(Shape::convex_polygon(
            vec![c + vec2(0.0, -6.0), c + vec2(7.0, 6.0), c + vec2(-7.0, 6.0)],
            p.warn,
            Stroke::NONE,
        ));
        ui.painter().text(c + vec2(0.0, 1.5), Align2::CENTER_CENTER, "!", semibold(10.0), Color32::BLACK);
        ui.add(egui::Label::new(RichText::new(text).size(13.0)).wrap());
    });
}

/// One-of-many switch.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, items: &[(T, &str)]) -> bool {
    let p = Palette::of(ui);
    let mut changed = false;
    Frame::new().fill(p.raised).corner_radius(CornerRadius::same(7)).inner_margin(Margin::same(3)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (v, label) in items {
                let on = *value == *v;
                let text = RichText::new(*label).font(if on { medium(13.0) } else { FontId::proportional(13.0) })
                    .color(if on { p.ink } else { p.ink2 });
                let b = egui::Button::new(text)
                    .fill(if on { p.panel } else { Color32::TRANSPARENT })
                    .corner_radius(CornerRadius::same(5))
                    .min_size(vec2(0.0, 24.0));
                if ui.add(b).on_hover_cursor(CursorIcon::PointingHand).clicked() && !on {
                    *value = *v;
                    changed = true;
                }
            }
        });
    });
    changed
}

/// Tab in the top bar: text with a rule under the active one.
pub fn tab(ui: &mut Ui, on: bool, label: &str) -> Response {
    let p = Palette::of(ui);
    let font = if on { medium(15.0) } else { FontId::proportional(15.0) };
    let g = ui.painter().layout_no_wrap(label.into(), font, if on { p.ink } else { p.ink2 });
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 20.0, 52.0), Sense::click());
    ui.painter().galley(r.center() - g.size() / 2.0, g, p.ink);
    if on || resp.hovered() {
        let bar = Rect::from_min_max(pos2(r.left() + 10.0, r.bottom() - 3.0), pos2(r.right() - 10.0, r.bottom()));
        ui.painter().rect_filled(bar, 1.5, if on { p.second } else { p.line });
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn primary(ui: &mut Ui, label: &str) -> Response {
    let p = Palette::of(ui);
    ui.add(egui::Button::new(RichText::new(label).font(medium(14.0)).color(Color32::WHITE)).fill(p.brand))
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// Short sample of a chart line: solid for measured, dashed for simulated.
pub fn swatch(ui: &mut Ui, color: Color32, dashed: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(22.0, 16.0), Sense::hover());
    let (a, b) = (r.left_center(), r.right_center());
    let s = Stroke::new(2.5, color);
    if dashed {
        ui.painter().extend(Shape::dashed_line(&[a, b], s, 6.0, 2.5));
    } else {
        ui.painter().line_segment([a, b], s);
    }
}

pub fn play_button(ui: &mut Ui, playing: bool) -> Response {
    let p = Palette::of(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    ui.painter().circle_filled(r.center(), 14.0, if resp.hovered() { p.line } else { p.raised });
    let c = r.center();
    if playing {
        for dx in [-3.5, 3.5] {
            ui.painter().rect_filled(Rect::from_center_size(c + vec2(dx, 0.0), vec2(3.5, 11.0)), 1.0, p.ink);
        }
    } else {
        ui.painter().add(Shape::convex_polygon(
            vec![c + vec2(-3.5, -6.0), c + vec2(6.5, 0.0), c + vec2(-3.5, 6.0)],
            p.ink,
            Stroke::NONE,
        ));
    }
    resp.on_hover_text(if playing { "Pause" } else { "Play the readings at the board's speed" })
}

/// The board's display: four red digits, decimal point after the first.
pub fn seven_segment(ui: &mut Ui, value: Option<u32>) {
    let w = ui.available_width();
    let h = (w * 0.36).min(104.0);
    let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let paint = ui.painter();
    paint.rect_filled(r, 10.0, Color32::from_rgb(0x17, 0x0c, 0x0d));
    let on = Color32::from_rgb(0xff, 0x3a, 0x2e);
    let off = Color32::from_rgb(0x2e, 0x16, 0x17);
    let dh = h * 0.64;
    let dw = dh * 0.54;
    let gap = dw * 0.42;
    let total = 4.0 * dw + 3.0 * gap;
    let x0 = r.center().x - total / 2.0;
    let y0 = r.center().y - dh / 2.0;
    const MAP: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];
    for i in 0..4 {
        let digit = value.map(|v| (v.min(9999) / 10u32.pow(3 - i)) % 10);
        let seg = digit.map_or(0, |d| MAP[d as usize]);
        let o = pos2(x0 + i as f32 * (dw + gap), y0);
        digit_segments(paint, o, dw, dh, |s| if seg >> s & 1 == 1 { on } else { off });
        if i == 0 {
            let c = pos2(o.x + dw + gap * 0.42, o.y + dh - 3.0);
            paint.circle_filled(c, dh * 0.055, if value.is_some() { on } else { off });
        }
    }
}

fn digit_segments(p: &egui::Painter, o: Pos2, w: f32, h: f32, color: impl Fn(u8) -> Color32) {
    let t = h * 0.115;
    let slant = |q: Pos2| pos2(q.x + (o.y + h - q.y) * 0.08, q.y);
    let bar = |a: Pos2, b: Pos2, c: Color32| {
        // Six-sided segment between two joints, leaving a hairline at each joint.
        let d = (b - a).normalized();
        let n = vec2(-d.y, d.x) * t / 2.0;
        let (a, b) = (a + d * t * 0.12, b - d * t * 0.12);
        let pts = [a, a + d * t / 2.0 + n, b - d * t / 2.0 + n, b, b - d * t / 2.0 - n, a + d * t / 2.0 - n];
        p.add(Shape::convex_polygon(pts.into_iter().map(slant).collect(), c, Stroke::NONE));
    };
    let (l, r) = (o.x + t / 2.0, o.x + w - t / 2.0);
    let (top, mid, bot) = (o.y + t / 2.0, o.y + h / 2.0, o.y + h - t / 2.0);
    bar(pos2(l, top), pos2(r, top), color(0));
    bar(pos2(r, top), pos2(r, mid), color(1));
    bar(pos2(r, mid), pos2(r, bot), color(2));
    bar(pos2(l, bot), pos2(r, bot), color(3));
    bar(pos2(l, mid), pos2(l, bot), color(4));
    bar(pos2(l, top), pos2(l, mid), color(5));
    bar(pos2(l, mid), pos2(r, mid), color(6));
}

/// Plot with the app's look: hairline grid, no frame, scroll zooms.
pub fn plot<'a>(ui: &Ui, id: &str) -> Plot<'a> {
    let p = Palette::of(ui);
    Plot::new(id.to_string())
        .show_background(false)
        .grid_color(p.line)
        .grid_fade(0.0)
        .x_grid_spacer(|i| ticks(i, 8.0))
        .y_grid_spacer(|i| ticks(i, 8.0))
        .x_axis_formatter(|m, _| decimal(m))
        .y_axis_formatter(|m, _| decimal(m))
        .allow_scroll(false)
        .show_crosshair(true)
        .cursor_color(p.ink2.gamma_multiply(0.5))
        .set_margin_fraction(vec2(0.0, 0.06))
}

pub fn style(dashed: bool) -> LineStyle {
    if dashed { LineStyle::Dashed { length: 9.0 } } else { LineStyle::Solid }
}

/// About `count` evenly spaced grid lines at 1, 2 or 5 times a power of ten.
pub fn ticks(input: GridInput, count: f64) -> Vec<GridMark> {
    let (lo, hi) = input.bounds;
    let raw = (hi - lo) / count;
    if !raw.is_finite() || raw <= 0.0 {
        return Vec::new();
    }
    let decade = 10f64.powf(raw.log10().floor());
    let step = decade * [1.0, 2.0, 5.0, 10.0].into_iter().find(|m| m * decade >= raw * 0.999).unwrap_or(10.0);
    let first = (lo / step).ceil() as i64;
    (first..)
        .map(|k| k as f64 * step)
        .take_while(|v| *v <= hi)
        .take(60)
        .map(|value| GridMark { value, step_size: step })
        .collect()
}

/// Tick label with just enough decimals for its step.
fn decimal(m: GridMark) -> String {
    let digits = (-m.step_size.log10().floor()).clamp(0.0, 6.0) as usize;
    let v = if m.value.abs() < m.step_size * 1e-6 { 0.0 } else { m.value };
    format!("{v:.digits$}").replace('-', "\u{2212}")
}

/// Grid for an axis that holds log10(value): lines at 1..9 of every decade.
pub fn log_grid(input: GridInput) -> Vec<GridMark> {
    let (lo, hi) = input.bounds;
    let mut out = Vec::new();
    if hi - lo > 12.0 {
        return out;
    }
    for d in lo.floor() as i32..=hi.ceil() as i32 {
        for m in 1..10 {
            let value = d as f64 + (m as f64).log10();
            if value >= lo && value <= hi {
                out.push(GridMark { value, step_size: if m == 1 { 1.0 } else { 0.1 } });
            }
        }
    }
    out
}

/// "100", "1k", "10k" at the decades (and at 2 and 5 when zoomed in).
pub fn log_label(mark: GridMark, range: &std::ops::RangeInclusive<f64>) -> String {
    let v = 10f64.powf(mark.value);
    let decade = (mark.value - mark.value.round()).abs() < 1e-6;
    let lead = (v / 10f64.powf(mark.value.floor())).round() as i32;
    if decade || (range.end() - range.start() < 1.5 && (lead == 2 || lead == 5)) {
        hertz(v)
    } else {
        String::new()
    }
}

pub fn hertz(v: f64) -> String {
    let (x, u) = if v >= 999.5 { (v / 1e3, "k") } else { (v, "") };
    if x >= 99.5 || (x - x.round()).abs() < 0.005 * x { format!("{x:.0}{u}") } else { format!("{x:.1}{u}") }
}
