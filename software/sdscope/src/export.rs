//! Report figures (SVG, PDF, PNG) and result tables (CSV, LaTeX).

use crate::accuracy::{Point, summarize, to_csv};
use crate::bits::Order;
use crate::dsp::{self, OSRS};
use crate::{Analysis, sim};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Origin {
    Board,
    /// A capture file that the simulator wrote.
    SimulatedFile,
    Simulator,
}

impl Origin {
    pub fn name(self) -> &'static str {
        match self {
            Self::Board => "measured",
            Self::SimulatedFile => "simulated file",
            Self::Simulator => "simulated",
        }
    }
}

/// One bitstream as it appears in the figures.
pub struct Entry<'a> {
    pub order: Order,
    pub origin: Origin,
    pub source: &'a str,
    pub a: &'a Analysis,
}

impl Entry<'_> {
    fn label(&self) -> String {
        let o = if self.order == Order::Second { "Second order" } else { "First order" };
        format!("{o}, {}", self.origin.name())
    }
    fn from_file(&self) -> bool {
        self.origin != Origin::Simulator
    }
    fn color(&self) -> &'static str {
        color(self.order)
    }
}

fn color(o: Order) -> &'static str {
    if o == Order::Second { "#1f4e79" } else { "#c55a11" }
}

const INK: &str = "#1a1a1a";
const INK2: &str = "#555";
const DASH: &str = "7 2.5";
const DOT: &str = "1.2 3.2";

struct Svg {
    w: f64,
    h: f64,
    body: String,
    clips: usize,
}

impl Svg {
    fn new(w: f64, h: f64) -> Self {
        Self { w, h, body: String::new(), clips: 0 }
    }
    fn text(&mut self, x: f64, y: f64, anchor: &str, size: f64, fill: &str, extra: &str, s: &str) {
        let s = s.replace('&', "&amp;").replace('<', "&lt;");
        let _ = write!(self.body, r#"<text x="{x:.1}" y="{y:.1}" text-anchor="{anchor}" font-size="{size}" fill="{fill}" {extra}>{s}</text>"#);
    }
    fn line(&mut self, a: (f64, f64), b: (f64, f64), stroke: &str, w: f64, dash: &str) {
        let _ = write!(
            self.body,
            r#"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}" stroke="{stroke}" stroke-width="{w}" stroke-dasharray="{}"/>"#,
            a.0, a.1, b.0, b.1, if dash.is_empty() { "none" } else { dash }
        );
    }
    fn finish(self) -> String {
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{0}" height="{1}" viewBox="0 0 {0} {1}" font-family="IBM Plex Sans"><rect width="{0}" height="{1}" fill="#fff"/>{2}</svg>"##,
            self.w, self.h, self.body
        )
    }
}

/// Axes box inside a figure, with data ranges mapped to it.
struct Axes {
    left: f64,
    top: f64,
    w: f64,
    h: f64,
    x: (f64, f64),
    y: (f64, f64),
}

impl Axes {
    fn px(&self, x: f64) -> f64 {
        self.left + (x - self.x.0) / (self.x.1 - self.x.0) * self.w
    }
    fn py(&self, y: f64) -> f64 {
        self.top + self.h - (y - self.y.0) / (self.y.1 - self.y.0) * self.h
    }

    fn frame(&self, s: &mut Svg, xt: &[(f64, String)], yt: &[(f64, String)], xl: &str, yl: &str, title: &str) {
        let (r, b) = (self.left + self.w, self.top + self.h);
        for (v, l) in xt {
            let x = self.px(*v);
            s.line((x, self.top), (x, b), "#e3e3e3", 0.7, "");
            if !l.is_empty() {
                s.text(x, b + 14.0, "middle", 10.5, INK, "", l);
            }
        }
        for (v, l) in yt {
            let y = self.py(*v);
            s.line((self.left, y), (r, y), "#e3e3e3", 0.7, "");
            s.text(self.left - 6.0, y + 3.6, "end", 10.5, INK, "", l);
        }
        s.line((self.left, b), (r, b), INK, 0.9, "");
        s.line((self.left, self.top), (self.left, b), INK, 0.9, "");
        s.text(self.left + self.w / 2.0, b + 30.0, "middle", 11.0, INK, "", xl);
        let (x, y) = (self.left - 34.0, self.top + self.h / 2.0);
        s.text(x, y, "middle", 11.0, INK, &format!(r#"transform="rotate(-90 {x:.1} {y:.1})""#), yl);
        s.text(self.left, self.top - 9.0, "start", 11.5, INK, r#"font-weight="600""#, title);
    }

    fn path(&self, s: &mut Svg, pts: impl IntoIterator<Item = (f64, f64)>, stroke: &str, w: f64, dash: &str, alpha: f64) {
        let mut d = String::new();
        for (x, y) in pts {
            if x.is_finite() && y.is_finite() {
                let _ = write!(d, "{}{:.2} {:.2}", if d.is_empty() { "M" } else { "L" }, self.px(x), self.py(y));
            }
        }
        if d.is_empty() {
            return;
        }
        s.clips += 1;
        let _ = write!(
            s.body,
            r#"<clipPath id="c{0}"><rect x="{1:.2}" y="{2:.2}" width="{3:.2}" height="{4:.2}"/></clipPath><path clip-path="url(#c{0})" d="{d}" fill="none" stroke="{stroke}" stroke-width="{w}" stroke-opacity="{alpha}" stroke-linejoin="round" stroke-dasharray="{5}"/>"#,
            s.clips, self.left, self.top - 1.0, self.w, self.h + 2.0, if dash.is_empty() { "none" } else { dash }
        );
    }

    fn dot(&self, s: &mut Svg, x: f64, y: f64, fill: &str, square: bool) {
        let (x, y) = (self.px(x), self.py(y));
        let _ = if square {
            write!(s.body, r##"<rect x="{:.2}" y="{:.2}" width="7" height="7" fill="{fill}" stroke="#fff" stroke-width="1"/>"##, x - 3.5, y - 3.5)
        } else {
            write!(s.body, r##"<circle cx="{x:.2}" cy="{y:.2}" r="4" fill="{fill}" stroke="#fff" stroke-width="1"/>"##)
        };
    }

    /// Legend rows from the bottom right (or top left) corner of the axes.
    fn legend(&self, s: &mut Svg, rows: &[(String, &str, &str, f64)], top_left: bool) {
        let width = 32.0 + rows.iter().map(|r| r.0.chars().count()).max().unwrap_or(0) as f64 * 5.3;
        let h = rows.len() as f64 * 14.0;
        let (x, y0) = if top_left {
            (self.left + 8.0, self.top + 8.0)
        } else {
            (self.left + self.w - width - 4.0, self.top + self.h - h - 6.0)
        };
        let _ = write!(s.body, r##"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" fill="#fff" fill-opacity="0.85"/>"##, x - 4.0, y0 - 3.0, width + 6.0, h + 5.0);
        for (i, (l, stroke, dash, w)) in rows.iter().enumerate() {
            let y = y0 + 7.0 + i as f64 * 14.0;
            s.line((x, y), (x + 22.0, y), stroke, *w, dash);
            s.text(x + 28.0, y + 3.5, "start", 10.0, INK, "", l);
        }
    }
}

/// Ticks at 1, 2 or 5 times a power of ten, with matching decimals.
fn ticks(lo: f64, hi: f64, count: f64) -> Vec<(f64, String)> {
    let raw = (hi - lo) / count;
    let decade = 10f64.powf(raw.log10().floor());
    let step = decade * [1.0, 2.0, 5.0, 10.0].into_iter().find(|m| m * decade >= raw * 0.999).unwrap_or(10.0);
    let digits = (-step.log10().floor()).max(0.0) as usize;
    ((lo / step - 1e-9).ceil() as i64..=(hi / step + 1e-9).floor() as i64)
        .map(|k| {
            let v = k as f64 * step;
            (v, format!("{:.*}", digits, if v == 0.0 { 0.0 } else { v }).replace('-', "\u{2212}"))
        })
        .collect()
}

/// Spectrum with slope fits, next to effective bits against OSR.
pub fn noise_figure(entries: &[Entry]) -> String {
    let mut s = Svg::new(680.0, 338.0);
    let db = |p: &f64| 10.0 * p.log10();
    let end = entries.iter().map(|e| e.a.fclk / 2.0).fold(10e3, f64::max).log10();
    let all = || entries.iter().flat_map(|e| e.a.smooth.p.iter().map(db)).filter(|v| v.is_finite());
    let lo = (all().fold(f64::MAX, f64::min) / 20.0).floor() * 20.0;
    let hi = (all().fold(f64::MIN, f64::max) / 20.0).ceil() * 20.0;
    let ax = Axes { left: 48.0, top: 26.0, w: 348.0, h: 226.0, x: (5f64.log10(), end + 0.02), y: (lo, hi) };
    let xt: Vec<_> = (0..=5)
        .flat_map(|d| (1..10).map(move |m| (d as f64 + (m as f64).log10(), m == 1)))
        .filter(|(v, _)| *v >= ax.x.0 && *v <= ax.x.1)
        .map(|(v, major)| {
            let f = 10f64.powf(v).round();
            let l = if !major { String::new() } else if f >= 1e3 { format!("{:.0}k", f / 1e3) } else { format!("{f:.0}") };
            (v, l)
        })
        .collect();
    ax.frame(&mut s, &xt, &ticks(lo, hi, 6.0), "Frequency (Hz)", "Noise density (dB re 1 V²/Hz)", "(a) Spectrum of the bitstream");
    for e in entries.iter().filter(|e| e.from_file() || entries.iter().all(|x| !x.from_file())) {
        let sp = &e.a.spectrum;
        ax.path(&mut s, thin(sp.f.iter().zip(&sp.p).map(|(f, p)| (f.log10(), db(p)))), e.color(), 0.5, "", 0.28);
    }
    for e in entries {
        let dash = if e.from_file() { "" } else { DASH };
        ax.path(&mut s, e.a.smooth.f.iter().zip(&e.a.smooth.p).map(|(f, p)| (f.log10(), db(p))), e.color(), 1.8, dash, 1.0);
    }
    for e in entries.iter().filter(|e| e.from_file() || entries.iter().all(|x| x.order != e.order || !x.from_file())) {
        if let Some(n) = e.a.shaping {
            ax.path(&mut s, [n.band.0, n.band.1].map(|f| (f.log10(), n.slope * f.log10() + n.at_1hz)), INK, 1.4, DOT, 1.0);
        }
    }

    // One legend for both panels, below them, so that it never covers the curves.
    let mut rows: Vec<(String, &str, &str, f64)> = entries
        .iter()
        .map(|e| {
            let k = e.a.shaping.map_or(String::new(), |k| format!(" ({:.0} dB/decade)", k.slope));
            (format!("{}{k}", e.label()), e.color(), if e.from_file() { "" } else { DASH }, 1.8)
        })
        .collect();
    rows.push(("Slope fit, 10 dB above the floor (a); linear theory (b)".into(), INK, DOT, 1.4));
    for (i, (l, stroke, dash, w)) in rows.iter().enumerate() {
        let (x, y) = (ax.left + (i % 2) as f64 * 270.0, 304.0 + (i / 2) as f64 * 14.0);
        s.line((x, y), (x + 22.0, y), stroke, *w, dash);
        s.text(x + 28.0, y + 3.5, "start", 10.0, INK, "", l);
    }

    let bits = || entries.iter().flat_map(|e| e.a.enob.iter().copied()).filter(|b| b.is_finite());
    let (lo, hi) = (bits().fold(f64::MAX, f64::min).floor() - 0.5, bits().fold(f64::MIN, f64::max).ceil() + 1.5);
    let ax = Axes { left: 454.0, top: 26.0, w: 214.0, h: 226.0, x: (3.75, 8.25), y: (lo, hi) };
    let xt: Vec<_> = OSRS.iter().map(|o| ((*o as f64).log2(), o.to_string())).collect();
    ax.frame(&mut s, &xt, &ticks(lo, hi, 7.0), "Oversampling ratio (OSR)", "Effective bits (5 V full scale)", "(b) Effective bits, sinc³ filter");
    for o in [Order::Second, Order::First] {
        ax.path(&mut s, OSRS.map(|n| ((n as f64).log2(), dsp::theory_bits(o == Order::Second, n))), color(o), 1.2, DOT, 0.9);
    }
    for e in entries {
        let pts: Vec<_> = OSRS.iter().zip(&e.a.enob).map(|(o, b)| ((*o as f64).log2(), *b)).filter(|p| p.1.is_finite()).collect();
        ax.path(&mut s, pts.clone(), e.color(), 1.8, if e.from_file() { "" } else { DASH }, 1.0);
        for (x, y) in pts {
            ax.dot(&mut s, x, y, e.color(), e.order == Order::First);
        }
    }
    s.finish()
}

/// Keeps the extremes of each narrow step so the vector file stays small.
fn thin(pts: impl Iterator<Item = (f64, f64)>) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut key = f64::NAN;
    let (mut lo, mut hi) = ((0.0, 0.0), (0.0, 0.0));
    for p in pts {
        let k = (p.0 * 160.0).floor();
        if k != key {
            if !key.is_nan() {
                out.extend(if lo.0 < hi.0 { [lo, hi] } else { [hi, lo] });
            }
            (key, lo, hi) = (k, p, p);
        } else {
            if p.1 < lo.1 {
                lo = p;
            }
            if p.1 > hi.1 {
                hi = p;
            }
        }
    }
    out
}

/// Error against the multimeter, with the target band.
pub fn accuracy_figure(points: &[Point], target: f64) -> String {
    let mut s = Svg::new(520.0, 270.0);
    let t = target * 1e3;
    let m = points.iter().map(|p| ((p.reading - p.input) * 1e3).abs()).fold(t * 1.4, f64::max) * 1.1;
    let ax = Axes { left: 52.0, top: 26.0, w: 456.0, h: 198.0, x: (0.0, 5.0), y: (-m, m) };
    let _ = write!(s.body, r##"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" fill="#dff0e0"/>"##, ax.left, ax.py(t), ax.w, ax.py(-t) - ax.py(t));
    ax.frame(&mut s, &ticks(0.0, 5.0, 5.0), &ticks(-m, m, 6.0), "Input, multimeter (V)", "Reading \u{2212} multimeter (mV)", "Accuracy after calibration");
    s.line((ax.left, ax.py(0.0)), (ax.left + ax.w, ax.py(0.0)), INK2, 0.9, "");
    s.text(ax.left + ax.w - 5.0, ax.py(t) + 12.0, "end", 10.0, INK2, "", &format!("Target ±{t:.0} mV"));
    let mut rows = Vec::new();
    for o in [Order::Second, Order::First] {
        let mut v: Vec<_> = points.iter().filter(|p| p.order == o).map(|p| (p.input, (p.reading - p.input) * 1e3)).collect();
        if v.is_empty() {
            continue;
        }
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        ax.path(&mut s, crate::accuracy::averaged(&v), color(o), 1.2, "", 1.0);
        for (x, y) in v {
            ax.dot(&mut s, x, y, color(o), o == Order::First);
        }
        rows.push((if o == Order::Second { "Second order" } else { "First order" }.to_string(), color(o), "", 1.8));
    }
    if rows.len() > 1 {
        ax.legend(&mut s, &rows, true);
    }
    s.finish()
}

/// Simulated integrator outputs over the first 1.5 ms.
pub fn integrator_figure(p: &sim::Params, run: &sim::Run) -> String {
    let mut s = Svg::new(620.0, 270.0);
    let ax = Axes { left: 48.0, top: 26.0, w: 560.0, h: 198.0, x: (0.0, 1.5), y: (0.0, 7.5) };
    let name = if p.order == Order::Second { "second" } else { "first" };
    ax.frame(&mut s, &ticks(0.0, 1.5, 6.0), &ticks(0.0, 7.5, 7.0), "Time (ms)", "Output (V)", &format!("Integrator outputs, {name} order (simulated)"));
    s.line((ax.left, ax.py(p.swing.1)), (ax.left + ax.w, ax.py(p.swing.1)), INK2, 1.0, "5 3");
    s.text(ax.left + ax.w - 4.0, ax.py(p.swing.1) - 5.0, "end", 10.0, INK2, "", "LM358 output limit");
    let pts = |v: &[f64]| -> Vec<(f64, f64)> { run.trace.t.iter().zip(v).map(|(t, y)| (t * 1e3, *y)).take_while(|p| p.0 <= 1.5).collect() };
    let mut rows = vec![("Integrator 1".to_string(), "#00866c", "", 1.6)];
    if p.order == Order::Second {
        ax.path(&mut s, pts(&run.trace.int2), "#6a4ce2", 1.4, "", 1.0);
        rows.push(("Integrator 2".to_string(), "#6a4ce2", "", 1.6));
    }
    ax.path(&mut s, pts(&run.trace.int1), "#00866c", 1.4, "", 1.0);
    ax.legend(&mut s, &rows, false);
    s.finish()
}

pub fn results_csv(entries: &[Entry]) -> String {
    let mut s = String::from("order,kind,source,clock_Hz,seconds,average_V,input_Hz,slope_dB_per_decade,slope_from_Hz,slope_to_Hz,noise_floor_dB");
    OSRS.iter().for_each(|o| s += &format!(",bits_OSR{o}"));
    s.push('\n');
    for e in entries {
        let a = e.a;
        let _ = write!(
            s,
            "{},{},{},{:.1},{:.2},{:.4},{},{}",
            if e.order == Order::Second { 2 } else { 1 },
            e.origin.name(),
            e.source.replace(',', " "),
            a.fclk,
            a.seconds,
            a.mean,
            a.sine.map_or(String::new(), |f| format!("{f:.3}")),
            a.shaping.map_or(",,,".into(), |k| {
                format!("{:.2},{:.0},{:.0},{:.1}", k.slope, k.band.0, k.band.1, 10.0 * k.floor.log10())
            }),
        );
        a.enob.iter().for_each(|b| s += &format!(",{b:.2}"));
        s.push('\n');
    }
    s
}

/// A booktabs table, ready for \input in the report.
pub fn results_tex(entries: &[Entry]) -> String {
    let mut s = String::from("% Needs \\usepackage{booktabs}\n\\begin{tabular}{@{}lrrrrrr@{}}\n\\toprule\n & Noise slope & \\multicolumn{5}{c}{Effective bits at OSR}\\\\\n\\cmidrule(l){3-7}\n & (dB/decade)");
    OSRS.iter().for_each(|o| s += &format!(" & {o}"));
    s += "\\\\\n\\midrule\n";
    for e in entries {
        s += &e.label();
        s += &e.a.shaping.map_or(" & --".into(), |k| format!(" & {:.1}", k.slope));
        e.a.enob.iter().for_each(|b| s += &format!(" & {b:.1}"));
        s += "\\\\\n";
    }
    s += "\\bottomrule\n\\end{tabular}\n";
    s
}

/// File name and content.
pub type File = (String, Vec<u8>);

/// One figure as SVG, PDF (for LaTeX) and PNG (for slides and the README).
fn figure_files(name: &str, svg: &str) -> Result<[File; 3], String> {
    use svg2pdf::usvg::{Options, Tree, fontdb::Database};
    let mut fonts = Database::new();
    fonts.load_font_data(include_bytes!("../assets/IBMPlexSans-Regular.ttf").to_vec());
    fonts.load_font_data(include_bytes!("../assets/IBMPlexSans-SemiBold.ttf").to_vec());
    let opt = Options { fontdb: Arc::new(fonts), font_family: "IBM Plex Sans".into(), ..Default::default() };
    let tree = Tree::from_str(svg, &opt).map_err(|e| e.to_string())?;
    let pdf = svg2pdf::to_pdf(&tree, Default::default(), svg2pdf::PageOptions { dpi: 96.0 }).map_err(|e| e.to_string())?;
    let scale = 3.0;
    let size = tree.size();
    let mut map = resvg::tiny_skia::Pixmap::new((size.width() * scale) as u32, (size.height() * scale) as u32).ok_or("Figure too large.")?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut map.as_mut());
    let png = map.encode_png().map_err(|e| e.to_string())?;
    Ok([(format!("{name}.svg"), svg.as_bytes().to_vec()), (format!("{name}.pdf"), pdf), (format!("{name}.png"), png)])
}

pub struct Report<'a> {
    pub entries: Vec<Entry<'a>>,
    pub points: &'a [Point],
    pub target: f64,
    pub sims: Vec<(sim::Params, &'a sim::Run)>,
}

/// Every figure and table as files in memory.
pub fn files(r: &Report) -> Result<Vec<File>, String> {
    let mut out = Vec::new();
    let mut fig = |name: &str, svg: String| -> Result<(), String> {
        out.extend(figure_files(name, &svg)?);
        Ok(())
    };
    if !r.entries.is_empty() {
        fig("noise_shaping", noise_figure(&r.entries))?;
    }
    for (p, run) in &r.sims {
        fig(if p.order == Order::Second { "integrators_second" } else { "integrators_first" }, integrator_figure(p, run))?;
    }
    if summarize(r.points, Order::Second).or(summarize(r.points, Order::First)).is_some() {
        fig("accuracy", accuracy_figure(r.points, r.target))?;
    }
    out.push(("results.csv".into(), results_csv(&r.entries).into_bytes()));
    out.push(("results.tex".into(), results_tex(&r.entries).into_bytes()));
    if !r.points.is_empty() {
        out.push(("accuracy.csv".into(), to_csv(r.points).into_bytes()));
    }
    Ok(out)
}

pub fn write(dir: &Path, files: &[File]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    for (name, data) in files {
        std::fs::write(dir.join(name), data).map_err(|e| format!("Could not write {name}: {e}"))?;
    }
    Ok(())
}

/// Writes every figure and table into `dir`. Returns the figure names without extension.
pub fn save(dir: &Path, r: &Report) -> Result<Vec<String>, String> {
    let files = files(r)?;
    write(dir, &files)?;
    Ok(files.iter().filter_map(|(n, _)| n.strip_suffix(".svg").map(String::from)).collect())
}

/// The files packed as one zip, for the browser.
pub fn zip(files: &[File]) -> Result<Vec<u8>, String> {
    use std::io::Write;
    let mut z = ::zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opt = ::zip::write::SimpleFileOptions::default();
    for (name, data) in files {
        z.start_file(name.as_str(), opt).and_then(|()| Ok(z.write_all(data)?)).map_err(|e| e.to_string())?;
    }
    Ok(z.finish().map_err(|e| e.to_string())?.into_inner())
}
