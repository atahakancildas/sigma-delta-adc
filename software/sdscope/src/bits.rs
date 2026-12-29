//! From logic edges to the modulator's bitstream.
//!
//! The flip-flop can only change on a clock edge, so every run of equal levels lasts a whole
//! number of clock periods. That makes the clock recoverable from the Q wire alone. If a clock
//! channel was captured too, it is used directly.

use crate::capture::{Capture, Channel};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    First,
    Second,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Wiring {
    /// Channel index of Q; `None` finds it.
    pub q: Option<usize>,
    /// Channel index of the clock; `None` finds it, and falls back to recovery from Q.
    pub clk: Option<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct Bits {
    /// Level of Q in each clock period.
    pub q: Vec<bool>,
    /// Start of each clock period in seconds.
    pub t: Vec<f64>,
    pub fclk: f64,
    /// True when the clock came from Q itself.
    pub recovered: bool,
    /// Worst distance of a run length from a whole number of periods (0 to 0.5).
    pub worst_fit: f64,
    pub used: String,
    pub warnings: Vec<String>,
}

impl Bits {
    /// Bitstream as 0 V / 5 V. In first-order mode the density is on Q-bar.
    pub fn volts(&self, order: Order, full_scale: f64) -> Vec<f64> {
        let one = order == Order::Second;
        self.q.iter().map(|&b| if b == one { full_scale } else { 0.0 }).collect()
    }
}

/// How regular a channel is: relative spread of its rising-to-rising period.
fn period_spread(c: &Channel) -> Option<f64> {
    if c.edges.len() < 200 {
        return None;
    }
    let p: Vec<f64> = c.edges.iter().zip(&c.edges[2..]).map(|(a, b)| (b - a) as f64).collect();
    let med = median(&p);
    let bad = p.iter().filter(|x| (**x - med).abs() > 0.2 * med).count();
    Some(bad as f64 / p.len() as f64)
}

pub fn median(x: &[f64]) -> f64 {
    let mut v = x.to_vec();
    let m = v.len() / 2;
    *v.select_nth_unstable_by(m, f64::total_cmp).1
}

pub fn extract(cap: &Capture, wiring: Wiring) -> Result<Bits, String> {
    let active: Vec<usize> =
        (0..cap.channels.len()).filter(|&i| cap.channels[i].edges.len() >= 200).collect();
    if active.is_empty() {
        return Err("No channel is switching. Check that the board is on, that the analyzer's GND \
                    is on the board's ground, and that Q goes to a channel."
            .into());
    }
    let clk = wiring.clk.or_else(|| {
        // Only with a second active channel: a lone regular signal is Q itself.
        (active.len() > 1)
            .then(|| {
                active
                    .iter()
                    .copied()
                    .filter(|&i| Some(i) != wiring.q)
                    .filter(|&i| period_spread(&cap.channels[i]).is_some_and(|s| s < 0.02))
                    .max_by_key(|&i| cap.channels[i].edges.len())
            })
            .flatten()
    });
    let q = wiring
        .q
        .or_else(|| {
            active
                .iter()
                .copied()
                .filter(|&i| Some(i) != clk)
                .max_by_key(|&i| (cap.channels[i].edges.len(), std::cmp::Reverse(i)))
        })
        .ok_or("Only the clock is switching; Q is not connected.")?;
    let qc = cap.channels.get(q).ok_or("The chosen Q channel is not in the file.")?;
    if qc.edges.len() < 200 {
        return Err(format!(
            "{} hardly switches ({} changes). The modulator may be stuck; check the input voltage \
             and the jumpers.",
            qc.name,
            qc.edges.len()
        ));
    }

    let mut out = match clk {
        Some(c) => {
            let cc = cap.channels.get(c).ok_or("The chosen clock channel is not in the file.")?;
            let mut b = with_clock(cap, cc, qc)?;
            b.used = format!("Q on {}, clock on {}", qc.name, cc.name);
            b
        }
        None => {
            let mut b = recover(cap, qc)?;
            b.used = format!("Q on {}, clock recovered from Q", qc.name);
            b
        }
    };
    if cap.rate / out.fclk < 8.0 {
        out.warnings.push("The sample rate is low. Capture at 1 MHz or more.".into());
    }
    if (out.q.len() as f64) < 100_000.0 {
        out.warnings.push(format!(
            "Short capture ({:.1} s). Ten seconds gives cleaner results.",
            out.q.len() as f64 / out.fclk
        ));
    }
    Ok(out)
}

/// Q changes on the rising clock edge, so it is steady at the falling edge. Read it there.
fn with_clock(cap: &Capture, clk: &Channel, q: &Channel) -> Result<Bits, String> {
    let mut fall: Vec<u64> = (0..clk.edges.len())
        .filter(|&i| !clk.level_after(i))
        .map(|i| clk.edges[i])
        .collect();
    if fall.len() < 100 {
        return Err("The clock channel hardly switches.".into());
    }
    let gaps: Vec<f64> = fall.windows(2).map(|w| (w[1] - w[0]) as f64).collect();
    let period = median(&gaps);
    let mut warnings = Vec::new();
    let before = fall.len();
    let mut last = None;
    fall.retain(|&e| {
        let keep = last.is_none_or(|l| (e - l) as f64 > 0.5 * period);
        if keep {
            last = Some(e);
        }
        keep
    });
    if fall.len() < before {
        warnings.push(format!(
            "Dropped {} false clock edges. Shorten the analyzer's ground lead.",
            before - fall.len()
        ));
    }
    let missing = fall.windows(2).filter(|w| (w[1] - w[0]) as f64 > 1.5 * period).count();
    if missing > 0 {
        warnings.push(format!("The clock has {missing} gaps. Take the capture again."));
    }
    let mut bits = Vec::with_capacity(fall.len());
    let mut k = 0;
    for &e in &fall {
        while k < q.edges.len() && q.edges[k] <= e {
            k += 1;
        }
        bits.push(q.first ^ (k % 2 == 1));
    }
    let span = (fall[fall.len() - 1] - fall[0]) as f64;
    Ok(Bits {
        fclk: cap.rate * (fall.len() - 1) as f64 / span,
        t: fall.iter().map(|&e| e as f64 / cap.rate).collect(),
        q: bits,
        warnings,
        ..Default::default()
    })
}

/// Clock recovery from Q alone.
fn recover(cap: &Capture, q: &Channel) -> Result<Bits, String> {
    let mut warnings = Vec::new();
    let mut edges: Vec<f64> = q.edges.iter().map(|&e| e as f64).collect();
    // Level right after edges[0]; dropping edges in pairs keeps the alternation.
    let first = q.level_after(0);
    let mut period = shortest_cluster(&edges)?;

    let before = edges.len();
    let mut clean: Vec<f64> = Vec::with_capacity(before);
    for &e in &edges {
        if clean.last().is_some_and(|l| e - l < 0.4 * period) && clean.len() > 1 {
            clean.pop(); // a spike: both of its edges go
        } else {
            clean.push(e);
        }
    }
    edges = clean;
    if edges.len() < before {
        warnings.push(format!(
            "Removed {} spikes shorter than half a clock. Shorten the analyzer's ground lead.",
            (before - edges.len()) / 2
        ));
    }

    let run: Vec<f64> = edges.windows(2).map(|w| w[1] - w[0]).collect();
    for _ in 0..6 {
        let n: f64 = run.iter().map(|d| (d / period).round().max(1.0)).sum();
        period = run.iter().sum::<f64>() / n;
    }
    // The 555 drifts, so the final count uses the average period around each run.
    let count: Vec<f64> = run.iter().map(|d| (d / period).round().max(1.0)).collect();
    let half = 200;
    let (mut sd, mut sn) = (vec![0.0; run.len() + 1], vec![0.0; run.len() + 1]);
    for i in 0..run.len() {
        sd[i + 1] = sd[i] + run[i];
        sn[i + 1] = sn[i] + count[i];
    }
    let (mut bits, mut t) = (Vec::new(), Vec::new());
    let (mut worst, mut unsure) = (0.0f64, 0usize);
    for i in 0..run.len() {
        let (a, b) = (i.saturating_sub(half), (i + half + 1).min(run.len()));
        let local = (sd[b] - sd[a]) / (sn[b] - sn[a]);
        let x = run[i] / local;
        let n = x.round().max(1.0);
        let miss = (x - n).abs();
        worst = worst.max(miss.min(0.5));
        unsure += (miss > 0.4) as usize;
        let level = first ^ (i % 2 == 1);
        for j in 0..n as usize {
            bits.push(level);
            t.push((edges[i] + j as f64 * run[i] / n) / cap.rate);
        }
    }
    if unsure > 0 {
        warnings.push(format!(
            "{unsure} runs do not fit a whole number of clocks. Capture the clock as well \
             (74HC74 pin 3)."
        ));
    }
    let span = edges[edges.len() - 1] - edges[0];
    Ok(Bits {
        fclk: cap.rate * bits.len() as f64 / span,
        q: bits,
        t,
        recovered: true,
        worst_fit: worst,
        warnings,
        ..Default::default()
    })
}

/// The one-clock run length: the shortest interval that many runs share.
fn shortest_cluster(edges: &[f64]) -> Result<f64, String> {
    let mut d: Vec<f64> = edges.windows(2).map(|w| w[1] - w[0]).collect();
    d.sort_unstable_by(f64::total_cmp);
    let need = (d.len() / 33).max(20);
    let mut hi = 0;
    for lo in 0..d.len() {
        if d[lo] < 3.0 {
            continue; // one or two samples: a spike, or the sample rate is far too low
        }
        while hi < d.len() && d[hi] <= 1.35 * d[lo] {
            hi += 1;
        }
        if hi - lo >= need {
            return Ok(median(&d[lo..hi]));
        }
    }
    Err("Cannot find a clock in this signal. Capture at 1 MHz or more.".into())
}
