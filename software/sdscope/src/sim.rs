//! Clock-by-clock model of the board's modulator, with the real part values.
//!
//! Between clock edges the inputs of both integrators are constant, so their ramps are computed
//! exactly instead of with small time steps. Signs follow the schematic: both integrators invert.

use crate::bits::{Bits, Order};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Params {
    pub order: Order,
    /// Input resistor R1a + trimmer, ohm.
    pub r1: f64,
    pub r2: f64,
    pub r3: f64,
    pub r4: f64,
    pub c1: f64,
    pub c2: f64,
    /// 555 timing parts.
    pub ra: f64,
    pub rb: f64,
    pub ct: f64,
    pub vref: f64,
    pub vdd: f64,
    /// Highest and lowest op-amp output (LM358 on the 9 V rail after the diode).
    pub swing: (f64, f64),
    pub vin_dc: f64,
    pub vin_amp: f64,
    pub vin_hz: f64,
    /// Random error on the input in each clock, V rms.
    pub input_noise: f64,
    /// Mains pickup on the input, V peak.
    pub hum: f64,
    /// Random error on the comparator threshold, V rms.
    pub comp_noise: f64,
    /// Clock period jitter, fraction rms.
    pub jitter: f64,
    pub seconds: f64,
    pub seed: u64,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            order: Order::Second,
            r1: 10e3,
            r2: 10e3,
            r3: 10e3,
            r4: 27e3,
            c1: 10e-9,
            c2: 10e-9,
            ra: 1e3,
            rb: 13e3,
            ct: 1e-9,
            vref: 2.5,
            vdd: 5.0,
            swing: (0.02, 6.8),
            vin_dc: 2.5,
            vin_amp: 1.0,
            vin_hz: 30.0,
            input_noise: 5e-3,
            hum: 0.0,
            comp_noise: 2e-3,
            jitter: 1e-3,
            seconds: 5.0,
            seed: 1,
        }
    }
}

impl Params {
    pub fn fclk(&self) -> f64 {
        1.44 / ((self.ra + 2.0 * self.rb) * self.ct)
    }
}

/// Integrator outputs at each clock edge, for the first part of the run.
#[derive(Clone, Debug, Default)]
pub struct Trace {
    pub t: Vec<f64>,
    pub vin: Vec<f64>,
    pub int1: Vec<f64>,
    pub int2: Vec<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct Run {
    pub bits: Bits,
    pub trace: Trace,
    pub int1_range: (f64, f64),
    pub int2_range: (f64, f64),
    /// Share of clocks with an integrator held at its output limit.
    pub clipped: f64,
}

/// Small, fast generator (xoshiro256++) so runs are repeatable without another dependency.
struct Rng([u64; 4], Option<f64>);

impl Rng {
    fn new(seed: u64) -> Self {
        let mut z = seed;
        Self(
            std::array::from_fn(|_| {
                z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
                let mut x = z;
                x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                x ^ (x >> 31)
            }),
            None,
        )
    }
    fn unit(&mut self) -> f64 {
        let s = &mut self.0;
        let out = s[0].wrapping_add(s[3]).rotate_left(23).wrapping_add(s[0]);
        let t = s[1] << 17;
        s[2] ^= s[0];
        s[3] ^= s[1];
        s[1] ^= s[2];
        s[0] ^= s[3];
        s[2] ^= t;
        s[3] = s[3].rotate_left(45);
        (out >> 11) as f64 / (1u64 << 53) as f64
    }
    fn normal(&mut self) -> f64 {
        if let Some(x) = self.1.take() {
            return x;
        }
        let r = (-2.0 * (1.0 - self.unit()).ln()).sqrt();
        let (s, c) = (2.0 * std::f64::consts::PI * self.unit()).sin_cos();
        self.1 = Some(r * s);
        r * c
    }
}

pub fn run(p: &Params) -> Run {
    let fclk = p.fclk();
    let n = (p.seconds * fclk) as usize;
    let mut rng = Rng::new(p.seed);
    let second = p.order == Order::Second;
    let (lo, hi) = p.swing;
    let (mut v1, mut v2) = (p.vref, p.vref);
    let mut now = 0.0;
    let mut out = Run {
        int1_range: (f64::MAX, f64::MIN),
        int2_range: (f64::MAX, f64::MIN),
        ..Default::default()
    };
    out.bits.q.reserve(n);
    out.bits.t.reserve(n);
    let mut clipped = 0usize;
    for k in 0..n {
        let compare = if second { v2 } else { v1 } + p.comp_noise * rng.normal();
        let q = compare > p.vref;
        out.bits.q.push(q);
        out.bits.t.push(now);
        let dt = (1.0 + p.jitter * rng.normal()) / fclk;
        let vin = p.vin_dc
            + p.vin_amp * (std::f64::consts::TAU * p.vin_hz * now).sin()
            + p.hum * (std::f64::consts::TAU * 50.0 * now).sin();
        if k < 4000 {
            out.trace.t.push(now);
            out.trace.vin.push(vin);
            out.trace.int1.push(v1);
            out.trace.int2.push(v2);
        }
        if k > 500 {
            out.int1_range = (out.int1_range.0.min(v1), out.int1_range.1.max(v1));
            out.int2_range = (out.int2_range.0.min(v2), out.int2_range.1.max(v2));
        }
        let vq = if q { p.vdd } else { 0.0 };
        // Outer feedback comes from Q-bar in second order and from Q in first order.
        let outer = if second { p.vdd - vq } else { vq };
        let vin_n = vin + p.input_noise * rng.normal();
        let d1 = -((vin_n - p.vref) / p.r1 + (outer - p.vref) / p.r2) / p.c1 * dt;
        let n1 = v1 + d1;
        if second {
            let d2 = -(((v1 + n1) / 2.0 - p.vref) / p.r3 + (vq - p.vref) / p.r4) / p.c2 * dt;
            let n2 = v2 + d2;
            v2 = n2.clamp(lo, hi);
            clipped += (v2 != n2) as usize;
        }
        v1 = n1.clamp(lo, hi);
        clipped += (v1 != n1) as usize;
        now += dt;
    }
    out.bits.fclk = n as f64 / now.max(1e-12);
    out.bits.used = "simulation".into();
    out.clipped = clipped as f64 / n.max(1) as f64;
    out
}

/// Samples a run the way the logic analyzer would: bit 0 = Q, bit 1 = clock (if asked for).
pub fn sample(b: &Bits, rate: f64, with_clock: bool) -> Vec<u8> {
    let end = b.t[b.t.len() - 1] + 1.0 / b.fclk;
    let mut k = 0;
    (0..(end * rate) as usize)
        .map(|i| {
            let t = i as f64 / rate;
            while k + 1 < b.t.len() && b.t[k + 1] <= t {
                k += 1;
            }
            let high = (t - b.t[k]) * b.fclk < 0.52;
            b.q[k] as u8 | ((with_clock && high) as u8) << 1
        })
        .collect()
}
