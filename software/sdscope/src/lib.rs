pub mod accuracy;
pub mod bits;
pub mod capture;
pub mod dsp;
pub mod export;
pub mod sim;

use bits::{Bits, Order};

/// Everything the app shows about one bitstream.
#[derive(Clone, Debug, Default)]
pub struct Analysis {
    pub mean: f64,
    pub fclk: f64,
    pub seconds: f64,
    pub bits: usize,
    pub spectrum: dsp::Spectrum,
    pub smooth: dsp::Spectrum,
    pub shaping: Option<dsp::Shaping>,
    pub sine: Option<f64>,
    pub enob: Vec<f64>,
    pub readings: Vec<u32>,
    /// Most clocks in a row without a change of Q.
    pub longest_run: usize,
}

impl Analysis {
    /// Inside its input range the loop never holds Q this long; the results mean nothing then.
    pub fn overloaded(&self) -> bool {
        self.longest_run > 20
    }
}

pub const FULL_SCALE: f64 = 5.0;
pub const WINDOW: usize = 5000;

pub fn analyze(b: &Bits, order: Order) -> Analysis {
    let v = b.volts(order, FULL_SCALE);
    let spectrum = dsp::spectrum(&v, b.fclk);
    let sine = dsp::refine(&v, &b.t, dsp::find_sine(&spectrum));
    Analysis {
        mean: v.iter().sum::<f64>() / v.len() as f64,
        fclk: b.fclk,
        seconds: v.len() as f64 / b.fclk,
        bits: v.len(),
        smooth: dsp::log_bins(&spectrum),
        shaping: dsp::shaping(&spectrum, sine),
        enob: dsp::enob(&v, &b.t, sine, FULL_SCALE),
        readings: dsp::readings(&v, FULL_SCALE, WINDOW),
        spectrum,
        sine,
        longest_run: b.q.chunk_by(|x, y| x == y).map(<[bool]>::len).max().unwrap_or(0),
    }
}

/// Order that a file name such as `second_order.sr` states.
pub fn order_in_name(name: &str) -> Option<Order> {
    let n = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    match (has(&["second", "2nd", "ikinci"]), has(&["first", "1st", "birinci"])) {
        (true, false) => Some(Order::Second),
        (false, true) => Some(Order::First),
        _ => None,
    }
}

/// Order that a capture's noise slope points to.
pub fn guess_order(a: &Analysis) -> Order {
    if a.shaping.is_some_and(|s| s.slope > 30.0) { Order::Second } else { Order::First }
}

/// Things about a capture that the person at the bench should check.
pub fn diagnose(b: &Bits, a: &Analysis, order: Order) -> Vec<String> {
    let mut out = b.warnings.clone();
    if a.overloaded() {
        out.push(format!(
            "Q stayed at one level for {} clocks. The input left the 0.75\u{2013}4.25 V range, or the \
             loop is unstable. Check the input's offset with a DC-coupled oscilloscope.",
            a.longest_run
        ));
    }
    if (a.fclk / DESIGN_CLOCK - 1.0).abs() > 0.15 {
        out.push(format!(
            "The clock runs at {:.1} kHz; the design value is {:.1} kHz.",
            a.fclk / 1e3,
            DESIGN_CLOCK / 1e3
        ));
    }
    if let Some(k) = a.shaping.filter(|_| !a.overloaded()).map(|s| s.slope) {
        if order == Order::Second && k < 28.0 && a.sine.is_some() {
            out.push(format!(
                "Noise rises {k:.0} dB/decade, closer to first order. Check the three jumpers."
            ));
        }
        if order == Order::First && k > 32.0 {
            out.push(format!(
                "Noise rises {k:.0} dB/decade, closer to second order. Check the three jumpers."
            ));
        }
    }
    if order == Order::First && a.sine.is_none() {
        out.push(
            "Constant input: first-order noise turns into separate tones, so its slope is not \
             meaningful. Use a 30 Hz sine."
                .into(),
        );
    }
    out
}

/// 555 clock with R_A = 1 k, R_B = 13 k, C = 1 nF.
pub const DESIGN_CLOCK: f64 = 1.44 / (27e3 * 1e-9);
