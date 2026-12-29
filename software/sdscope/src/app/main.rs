#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accuracy;
mod files;
mod signal;
mod simulator;
mod spectrum;
mod state;
mod theme;
mod widgets;

use eframe::egui::{self, Frame, Margin, RichText, Ui, vec2};
use sdscope::bits::{Order, Wiring};
use sdscope::export::Origin;
use files::Use;
use sdscope::{capture, export, sim};
use state::{Data, Event, Kind, Pick, Track, order_name, slot};
use std::sync::{Arc, mpsc};
use theme::Palette;
use widgets::*;

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Spectrum,
    Signal,
    Simulator,
    Accuracy,
}

pub struct App {
    tab: Tab,
    tracks: [Track; 2],
    pick: Pick,
    tx: mpsc::Sender<Event>,
    rx: mpsc::Receiver<Event>,
    loading: usize,
    message: Option<(bool, String)>,

    reading: f64,
    playing: bool,

    spectrum: spectrum::View,
    signal: signal::View,
    sim: sim::Params,
    sim_version: u64,
    sim_done: [u64; 2],
    sim_busy: [bool; 2],
    accuracy: accuracy::View,
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/logo.png"))
        .expect("the built-in logo is a valid PNG");
    let files: Vec<std::path::PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("ΣΔ Scope")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([1220.0, 640.0])
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native(
        "sdscope",
        options,
        Box::new(|cc| {
            let mut app = App::new(cc);
            for f in files {
                app.open_path(&cc.egui_ctx, f);
            }
            Ok(Box::new(app))
        }),
    )
}

/// Real captures and readings of the finished board, shown when the web version opens.
#[cfg(target_arch = "wasm32")]
mod board {
    pub const FIRST: &[u8] = include_bytes!("../../samples/board_first_order.sr");
    pub const SECOND: &[u8] = include_bytes!("../../samples/board_second_order.sr");
    pub const ACCURACY: &str = include_str!("../../samples/board_accuracy.csv");
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast;
    let page = web_sys::window().and_then(|w| w.document()).expect("a page");
    let canvas: web_sys::HtmlCanvasElement = page.get_element_by_id("app").expect("the canvas").unchecked_into();
    wasm_bindgen_futures::spawn_local(async move {
        let started = eframe::WebRunner::new()
            .start(
                canvas,
                Default::default(),
                Box::new(|cc| {
                    let mut app = App::new(cc);
                    if app.accuracy.points.is_empty() {
                        app.accuracy.points = sdscope::accuracy::from_csv(board::ACCURACY);
                    }
                    for (name, data) in [("first_order.sr", board::FIRST), ("second_order.sr", board::SECOND)] {
                        app.open(&cc.egui_ctx, name.into(), || Ok(data.to_vec()), None);
                    }
                    Ok(Box::new(app))
                }),
            )
            .await;
        if let Some(e) = page.get_element_by_id("loading") {
            match started {
                Ok(()) => e.remove(),
                Err(_) => e.set_text_content(Some("This browser could not start the program. It needs WebGL.")),
            }
        }
    });
}

/// Lets the page draw once before a long calculation blocks it.
#[cfg(target_arch = "wasm32")]
async fn breathe() {
    let wait = js_sys::Promise::new(&mut |done, _| {
        let _ = web_sys::window().map(|w| w.set_timeout_with_callback_and_timeout_and_arguments_0(&done, 30));
    });
    let _ = wasm_bindgen_futures::JsFuture::from(wait).await;
}

/// A bug on an odd file must not leave the app waiting forever.
fn guard<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .unwrap_or_else(|_| Err("The analysis failed on this file. Please report it with the file.".into()))
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install(&cc.egui_ctx);
        egui_extras_logo(&cc.egui_ctx);
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            tab: Tab::Spectrum,
            tracks: Default::default(),
            pick: Pick { order: Order::Second, kind: Kind::Simulated },
            tx,
            rx,
            loading: 0,
            message: None,
            reading: 0.0,
            playing: false,
            spectrum: Default::default(),
            signal: Default::default(),
            sim: Default::default(),
            sim_version: 1,
            sim_done: [0; 2],
            sim_busy: [false; 2],
            accuracy: accuracy::View::load(cc.storage),
        };
        // Lets the screenshots in the README be taken from the command line.
        match std::env::var("SDSCOPE_TAB").as_deref() {
            Ok("signal") => app.tab = Tab::Signal,
            Ok("simulator") => app.tab = Tab::Simulator,
            Ok("accuracy") => app.tab = Tab::Accuracy,
            _ => {}
        }
        match std::env::var("SDSCOPE_THEME").as_deref() {
            Ok("light") => cc.egui_ctx.set_theme(egui::Theme::Light),
            Ok("dark") => cc.egui_ctx.set_theme(egui::Theme::Dark),
            _ => {}
        }
        app
    }

    fn track(&self, p: Pick) -> Option<&Arc<Data>> {
        self.tracks[slot(p.order)].get(p.kind)
    }

    /// Runs `f` off the interface thread.
    fn job(&self, ctx: &egui::Context, f: impl FnOnce() -> Event + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(async move {
            breathe().await;
            let _ = tx.send(f());
            ctx.request_repaint();
        });
    }

    fn open(
        &mut self,
        ctx: &egui::Context,
        name: String,
        read: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static,
        order: Option<Order>,
    ) {
        self.loading += 1;
        self.message = None;
        self.job(ctx, move || {
            let data = guard(|| {
                let cap = capture::read_bytes(&read()?)?;
                Data::from_capture(name.clone(), Arc::new(cap), Wiring::default(), order)
            });
            Event::Loaded { data, name }
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn open_path(&mut self, ctx: &egui::Context, path: std::path::PathBuf) {
        let name = file_name(&path);
        self.open(ctx, name, move || std::fs::read(&path).map_err(|e| format!("Cannot open the file: {e}")), None);
    }

    fn drop_file(&mut self, ctx: &egui::Context, f: egui::DroppedFileHandle) {
        let name = file_name(f.path());
        #[cfg(not(target_arch = "wasm32"))]
        self.open(ctx, name, move || f.bytes(), None);
        #[cfg(target_arch = "wasm32")]
        {
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            wasm_bindgen_futures::spawn_local(async move {
                let _ = tx.send(Event::Picked { what: Use::Dropped, name, data: f.bytes_async().await });
                ctx.request_repaint();
            });
        }
    }

    /// Asks for a file. Its content arrives later as an event.
    fn pick_file(&mut self, ctx: &egui::Context, what: Use) {
        let (title, extensions): (_, &[&str]) = match what {
            Use::Capture(o) => (format!("Open the {} capture", order_name(o).to_lowercase()), &["sr", "csv"]),
            _ => ("Open the readings".into(), &["csv"]),
        };
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = files::pick(&title, extensions) {
            self.job(ctx, move || Event::Picked {
                what,
                name: file_name(&path),
                data: std::fs::read(&path).map_err(|e| format!("Cannot open the file: {e}")),
            });
        }
        #[cfg(target_arch = "wasm32")]
        {
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            let dialog = rfd::AsyncFileDialog::new().add_filter("Files", extensions).set_title(title);
            wasm_bindgen_futures::spawn_local(async move {
                if let Some(f) = dialog.pick_file().await {
                    let data = Ok(f.read().await);
                    let _ = tx.send(Event::Picked { what, name: f.file_name(), data });
                    ctx.request_repaint();
                }
            });
        }
    }

    fn reanalyze(&mut self, ctx: &egui::Context, d: &Data, wiring: Wiring, order: Order) {
        let (name, Some(cap)) = (d.name.clone(), d.capture.clone()) else { return };
        self.loading += 1;
        self.message = None;
        self.job(ctx, move || Event::Loaded {
            data: guard(|| Data::from_capture(name.clone(), cap, wiring, Some(order))),
            name,
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(e) = self.rx.try_recv() {
            match e {
                Event::Loaded { data: Ok(d), .. } => {
                    self.loading -= 1;
                    self.pick = Pick { order: d.order, kind: Kind::Measured };
                    self.reading = 0.0;
                    self.signal.reset();
                    let i = slot(d.order);
                    self.tracks[i].measured = Some(Arc::new(d));
                }
                Event::Loaded { data: Err(e), name } => {
                    self.loading -= 1;
                    self.message = Some((false, format!("{name}: {e}")));
                }
                Event::Simulated { order, run, data, version } => {
                    let i = slot(order);
                    self.sim_busy[i] = false;
                    self.sim_done[i] = version;
                    self.tracks[i].simulated = Some(Arc::new(data));
                    self.tracks[i].run = Some(run);
                }
                Event::Picked { what: Use::Points, name, data } => match data {
                    Ok(d) => self.accuracy.points = sdscope::accuracy::from_csv(&String::from_utf8_lossy(&d)),
                    Err(e) => self.message = Some((false, format!("{name}: {e}"))),
                },
                Event::Picked { what, name, data } => {
                    let order = if let Use::Capture(o) = what { Some(o) } else { None };
                    self.open(ctx, name, move || data, order);
                }
                Event::Exported(r) => {
                    self.loading -= 1;
                    self.message = files::message(r);
                }
            }
        }
        for order in [Order::Second, Order::First] {
            let i = slot(order);
            if !self.sim_busy[i] && self.sim_done[i] != self.sim_version {
                self.sim_busy[i] = true;
                let (p, version) = (sim::Params { order, ..self.sim }, self.sim_version);
                self.job(ctx, move || {
                    let run = sim::run(&p);
                    let data = Data::from_sim(&run, &p);
                    Event::Simulated { order, run: Arc::new(run), data, version }
                });
            }
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for f in dropped {
            self.drop_file(ctx, f);
        }
    }

    fn top_bar(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            ui.add(egui::Image::new(&logo(ui.ctx())).fit_to_exact_size(vec2(28.0, 28.0)));
            ui.label(RichText::new("ΣΔ Scope").font(theme::semibold(17.0)));
            ui.add_space(20.0);
            ui.spacing_mut().item_spacing.x = 4.0;
            for (t, name) in [
                (Tab::Spectrum, "Spectrum"),
                (Tab::Signal, "Signal"),
                (Tab::Simulator, "Simulator"),
                (Tab::Accuracy, "Accuracy"),
            ] {
                if tab(ui, self.tab == t, name).clicked() {
                    self.tab = t;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let dark = ui.visuals().dark_mode;
                if ui.button(if dark { "Light" } else { "Dark" }).clicked() {
                    ui.ctx().set_theme(if dark { egui::Theme::Light } else { egui::Theme::Dark });
                }
                if primary(ui, "Export for report…").on_hover_text("Figures as PDF, PNG and SVG, results as CSV and a LaTeX table").clicked() {
                    self.export(ui.ctx());
                }
                if self.loading > 0 {
                    ui.spinner();
                }
            });
        });
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let p = Palette::of(ui);
        let data = self.track(self.pick).cloned();
        let shown = data.as_ref().filter(|d| !d.a.readings.is_empty()).map(|d| {
            let n = d.a.readings.len();
            self.reading = self.reading.min(n as f64 - 1.0);
            (self.reading as usize, n, d.a.readings[self.reading as usize])
        });
        seven_segment(ui, shown.map(|s| s.2));
        if let (Some(d), Some((i, n, _))) = (&data, shown) {
            ui.horizontal(|ui| {
                if play_button(ui, self.playing).clicked() {
                    self.playing = !self.playing;
                    if self.playing && i + 1 >= n {
                        self.reading = 0.0;
                    }
                }
                let mut at = i as f64;
                ui.spacing_mut().slider_width = ui.available_width() - 8.0;
                ui.spacing_mut().interact_size.y = 18.0;
                if ui.add(egui::Slider::new(&mut at, 0.0..=(n - 1) as f64).show_value(false).step_by(1.0)).changed() {
                    self.reading = at;
                    self.playing = false;
                }
            });
            note(ui, format!("Reading {} of {n}, average {:.3} V", i + 1, d.a.mean));
            if self.playing {
                // One reading every 5000 clocks, as on the board.
                self.reading += ui.input(|i| i.stable_dt) as f64 * d.a.fclk / sdscope::WINDOW as f64;
                if self.reading >= (n - 1) as f64 {
                    self.reading = (n - 1) as f64;
                    self.playing = false;
                }
                ui.ctx().request_repaint();
            }
        }

        if let Some((ok, m)) = self.message.clone() {
            ui.add_space(10.0);
            if ok { note(ui, m) } else { warning(ui, &m) }
        }

        for order in [Order::Second, Order::First] {
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(2.0);
            title(ui, order_name(order));
            for kind in [Kind::Measured, Kind::Simulated] {
                self.source_row(ui, Pick { order, kind }, p.order(order));
            }
            if let Some(d) = self.tracks[slot(order)].measured.clone() {
                for w in &d.warnings {
                    warning(ui, w);
                }
            }
        }
    }

    fn source_row(&mut self, ui: &mut Ui, pick: Pick, color: egui::Color32) {
        let i = slot(pick.order);
        let data = self.tracks[i].get(pick.kind).cloned();
        let measured = pick.kind == Kind::Measured;
        if self.pick == pick && data.is_some() {
            let r = egui::Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 28.0)).expand2(vec2(8.0, 2.0));
            ui.painter().rect_filled(r, 6.0, Palette::of(ui).raised.gamma_multiply(0.7));
        }
        ui.horizontal(|ui| {
            swatch(ui, color, !measured);
            let Some(d) = data.clone() else {
                if measured {
                    if ui.button("Open capture…").clicked() {
                        self.pick_file(ui.ctx(), Use::Capture(pick.order));
                    }
                } else {
                    note(ui, "Simulating…");
                }
                return;
            };
            let on = self.pick == pick;
            let name = if measured { d.name.as_str() } else { "Simulation" };
            let text = RichText::new(name).font(if on { theme::medium(14.0) } else { egui::FontId::proportional(14.0) });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let t = &mut self.tracks[i];
                let hide = if measured { &mut t.hide_measured } else { &mut t.hide_simulated };
                let mut show = !*hide;
                if ui.checkbox(&mut show, "").on_hover_text("Show in the charts").changed() {
                    *hide = !show;
                }
                if measured {
                    ui.menu_button("Edit", |ui| self.edit_menu(ui, pick, &d));
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let r = ui.add(egui::Label::new(text).truncate().sense(egui::Sense::click()));
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Show on the display and in Signal").clicked() {
                        self.pick = pick;
                        self.reading = 0.0;
                        self.signal.reset();
                    }
                });
            });
        });
        if let Some(d) = data.filter(|_| measured) {
            note(ui, format!("{:.2} kHz, {:.1} s. {}.", d.a.fclk / 1e3, d.a.seconds, d.bits.used));
            if d.origin() == Origin::SimulatedFile {
                note(ui, "Made by the simulator, not measured on the board.");
            }
        }
    }

    fn edit_menu(&mut self, ui: &mut Ui, pick: Pick, d: &Arc<Data>) {
        if ui.button("Replace capture…").clicked() {
            self.pick_file(ui.ctx(), Use::Capture(pick.order));
            ui.close();
        }
        let other = if pick.order == Order::Second { Order::First } else { Order::Second };
        if ui.button(format!("Treat as {}", order_name(other).to_lowercase())).clicked() {
            self.tracks[slot(pick.order)].measured = None;
            self.reanalyze(ui.ctx(), d, d.wiring, other);
            ui.close();
        }
        if let Some(cap) = &d.capture {
            let mut w = d.wiring;
            ui.separator();
            for (label, value, auto) in [("Q", &mut w.q, "Find"), ("Clock", &mut w.clk, "Find, or recover from Q")] {
                ui.menu_button(format!("{label} channel"), |ui| {
                    ui.radio_value(value, None, auto);
                    for (i, c) in cap.channels.iter().enumerate() {
                        ui.radio_value(value, Some(i), &c.name);
                    }
                });
            }
            if w != d.wiring {
                self.reanalyze(ui.ctx(), d, w, pick.order);
                ui.close();
            }
        }
        ui.separator();
        if ui.button("Remove").clicked() {
            self.tracks[slot(pick.order)].measured = None;
            self.pick = Pick { kind: Kind::Simulated, ..pick };
            ui.close();
        }
    }

    fn export(&mut self, ctx: &egui::Context) {
        let Some(target) = files::target() else { return };
        self.loading += 1;
        let data: Vec<_> = self.visible();
        let points = self.accuracy.points.clone();
        let params = self.sim;
        let runs: Vec<_> = [Order::Second, Order::First]
            .into_iter()
            .filter_map(|order| Some((sim::Params { order, ..params }, self.tracks[slot(order)].run.clone()?)))
            .collect();
        self.job(ctx, move || {
            let report = export::Report {
                entries: data
                    .iter()
                    .map(|(order, _, d)| export::Entry { order: *order, origin: d.origin(), source: &d.name, a: &d.a })
                    .collect(),
                points: &points,
                target: accuracy::TARGET,
                sims: runs.iter().map(|(p, r)| (*p, r.as_ref())).collect(),
            };
            Event::Exported(guard(|| target.write(&export::files(&report)?)))
        });
    }
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name().map_or("capture".into(), |n| n.to_string_lossy().into_owned())
}

fn logo(ctx: &egui::Context) -> egui::TextureHandle {
    ctx.data(|d| d.get_temp(egui::Id::unique("logo"))).expect("installed at start")
}

fn egui_extras_logo(ctx: &egui::Context) {
    let img = image::load_from_memory(include_bytes!("../../assets/logo.png"))
        .expect("the built-in logo is a valid PNG")
        .resize_exact(112, 112, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let tex = ctx.load_texture(
        "logo",
        egui::ColorImage::from_rgba_unmultiplied([112, 112], img.as_raw()),
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("logo"), tex));
}

/// The layout needs 1220 points of width, so a phone or a narrow window shows it smaller.
#[cfg(target_arch = "wasm32")]
fn fit_small_screen(ctx: &egui::Context) {
    let width = ctx.input(|i| i.viewport_rect().width()) * ctx.zoom_factor();
    let zoom = (width / 1220.0).clamp(0.3, 1.0);
    if (zoom - ctx.zoom_factor()).abs() > 0.005 {
        ctx.set_zoom_factor(zoom);
    }
}

impl eframe::App for App {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.accuracy.save(storage);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        #[cfg(target_arch = "wasm32")]
        fit_small_screen(ui.ctx());
        self.poll(&ui.ctx().clone());
        let p = Palette::of(ui);
        egui::Panel::top("top")
            .exact_size(52.0)
            .frame(Frame::new().fill(p.panel).inner_margin(Margin::symmetric(16, 0)))
            .show(ui, |ui| self.top_bar(ui));
        egui::Panel::left("sources")
            .resizable(false)
            .exact_size(296.0)
            .frame(Frame::new().fill(p.panel).inner_margin(Margin::same(16)))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.sidebar(ui));
            });
        egui::CentralPanel::no_frame()
            .frame(Frame::new().fill(p.ground).inner_margin(Margin::same(16)))
            .show(ui, |ui| match self.tab {
                Tab::Spectrum => self.spectrum_tab(ui),
                Tab::Signal => self.signal_tab(ui),
                Tab::Simulator => self.simulator_tab(ui),
                Tab::Accuracy => self.accuracy_tab(ui),
            });
    }
}
