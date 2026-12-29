use crate::files::{Outcome, Use};
use egui_plot::PlotPoint;
use sdscope::bits::{self, Bits, Order, Wiring};
use sdscope::capture::Capture;
use sdscope::export::Origin;
use sdscope::{Analysis, FULL_SCALE, analyze, diagnose, dsp, guess_order, order_in_name, sim};
use std::sync::Arc;

/// One analyzed bitstream with its plot points ready to draw.
pub struct Data {
    pub name: String,
    pub order: Order,
    pub bits: Bits,
    pub volts: Vec<f64>,
    pub a: Analysis,
    pub warnings: Vec<String>,
    /// (log10 Hz, dB): envelope of the raw spectrum, and its smoothed version.
    pub raw: Vec<PlotPoint>,
    pub smooth: Vec<PlotPoint>,
    /// Kept for captures so that channels or the order can be changed later.
    pub capture: Option<Arc<Capture>>,
    pub wiring: Wiring,
}

impl Data {
    pub fn origin(&self) -> Origin {
        match &self.capture {
            None => Origin::Simulator,
            Some(c) if c.simulated => Origin::SimulatedFile,
            Some(_) => Origin::Board,
        }
    }

    fn build(name: String, bits: Bits, order: Option<Order>) -> Self {
        let first = analyze(&bits, order.unwrap_or(Order::Second));
        let guess = order.unwrap_or_else(|| guess_order(&first));
        // The order only flips the sign of the bitstream, so most of the work can be kept.
        let a = if order.is_none() && guess == Order::First {
            analyze(&bits, guess)
        } else {
            first
        };
        let db = |s: &dsp::Spectrum| -> Vec<PlotPoint> {
            s.f.iter().zip(&s.p).map(|(f, p)| PlotPoint::new(f.log10(), 10.0 * p.log10())).collect()
        };
        Self {
            name,
            order: guess,
            volts: bits.volts(guess, FULL_SCALE),
            warnings: diagnose(&bits, &a, guess),
            raw: envelope(&db(&a.spectrum)),
            smooth: db(&a.smooth),
            a,
            bits,
            capture: None,
            wiring: Wiring::default(),
        }
    }

    pub fn from_capture(name: String, cap: Arc<Capture>, wiring: Wiring, order: Option<Order>) -> Result<Self, String> {
        let bits = bits::extract(&cap, wiring)?;
        let order = order.or_else(|| order_in_name(&name));
        let mut d = Self::build(name, bits, order);
        d.capture = Some(cap);
        d.wiring = wiring;
        Ok(d)
    }

    pub fn from_sim(run: &sim::Run, p: &sim::Params) -> Self {
        let mut d = Self::build("Simulation".into(), run.bits.clone(), Some(p.order));
        d.warnings.clear();
        d
    }
}

/// Keeps the lowest and highest point of every narrow frequency step, so that the dense upper
/// decades draw quickly and still show every peak.
fn envelope(pts: &[PlotPoint]) -> Vec<PlotPoint> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < pts.len() {
        let key = (pts[i].x * 300.0).floor();
        let start = i;
        while i < pts.len() && (pts[i].x * 300.0).floor() == key {
            i += 1;
        }
        let s = &pts[start..i];
        if s.len() < 3 {
            out.extend_from_slice(s);
        } else {
            let lo = s.iter().min_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
            let hi = s.iter().max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
            let (a, b) = if lo.x < hi.x { (lo, hi) } else { (hi, lo) };
            out.push(*a);
            out.push(*b);
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Measured,
    Simulated,
}

/// Which bitstream the display and the Signal tab show.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pick {
    pub order: Order,
    pub kind: Kind,
}

pub fn order_name(o: Order) -> &'static str {
    match o {
        Order::Second => "Second order",
        Order::First => "First order",
    }
}

#[derive(Default)]
pub struct Track {
    pub measured: Option<Arc<Data>>,
    pub simulated: Option<Arc<Data>>,
    pub run: Option<Arc<sim::Run>>,
    pub hide_measured: bool,
    pub hide_simulated: bool,
}

impl Track {
    pub fn get(&self, k: Kind) -> Option<&Arc<Data>> {
        match k {
            Kind::Measured => self.measured.as_ref(),
            Kind::Simulated => self.simulated.as_ref(),
        }
    }
    pub fn shown(&self, k: Kind) -> Option<&Arc<Data>> {
        let hidden = match k {
            Kind::Measured => self.hide_measured,
            Kind::Simulated => self.hide_simulated,
        };
        self.get(k).filter(|_| !hidden)
    }
}

pub fn slot(o: Order) -> usize {
    (o == Order::First) as usize
}

/// Results that arrive from background threads.
pub enum Event {
    Loaded { data: Result<Data, String>, name: String },
    Simulated { order: Order, run: Arc<sim::Run>, data: Data, version: u64 },
    Picked { what: Use, name: String, data: Result<Vec<u8>, String> },
    Exported(Outcome),
}
