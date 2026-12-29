//! Spectrum, noise slope, sinc3 decimation, effective bits and the software copy of the display.

use rustfft::{FftPlanner, num_complex::Complex};
use std::f64::consts::PI;

pub const OSRS: [usize; 5] = [16, 32, 64, 128, 256];

#[derive(Clone, Debug, Default)]
pub struct Spectrum {
    pub f: Vec<f64>,
    /// Power density, V^2/Hz.
    pub p: Vec<f64>,
}

/// Averaged Hann-window periodogram with 50 % overlap, mean removed, DC bin dropped.
pub fn spectrum(volts: &[f64], fclk: f64) -> Spectrum {
    let n = (1usize << 15).min(1 << (volts.len() as f64 / 4.0).log2().floor().max(4.0) as u32);
    let win: Vec<f64> =
        (0..n).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f64 / (n - 1) as f64).cos()).collect();
    let mean = volts.iter().sum::<f64>() / volts.len() as f64;
    let fft = FftPlanner::new().plan_fft_forward(n);
    let mut scratch = vec![Complex::default(); fft.get_inplace_scratch_len()];
    let mut acc = vec![0.0; n / 2 + 1];
    let mut buf = vec![Complex::default(); n];
    let mut count = 0.0;
    let mut start = 0;
    while start + n <= volts.len() {
        for i in 0..n {
            buf[i] = Complex::new((volts[start + i] - mean) * win[i], 0.0);
        }
        fft.process_with_scratch(&mut buf, &mut scratch);
        for (a, b) in acc.iter_mut().zip(&buf) {
            *a += b.norm_sqr();
        }
        count += 1.0;
        start += n / 2;
    }
    let scale = 2.0 / (fclk * win.iter().map(|w| w * w).sum::<f64>() * count);
    Spectrum {
        f: (1..=n / 2).map(|i| i as f64 * fclk / n as f64).collect(),
        p: acc[1..].iter().map(|a| a * scale).collect(),
    }
}

/// Average power in equal steps on the log axis (20 per decade).
pub fn log_bins(s: &Spectrum) -> Spectrum {
    let mut out = Spectrum::default();
    let mut i = 0;
    while i < s.f.len() {
        let key = (s.f[i].log10() * 20.0).floor();
        let (mut f, mut p, mut n) = (0.0, 0.0, 0.0);
        while i < s.f.len() && (s.f[i].log10() * 20.0).floor() == key {
            f += s.f[i];
            p += s.p[i];
            n += 1.0;
            i += 1;
        }
        out.f.push(f / n);
        out.p.push(p / n);
    }
    out
}

/// Straight line through the smoothed noise: (dB per decade, dB at 1 Hz).
pub fn slope(s: &Spectrum, band: (f64, f64)) -> Option<(f64, f64)> {
    let b = log_bins(s);
    let pts: Vec<(f64, f64)> =
        b.f.iter()
            .zip(&b.p)
            .filter(|(f, _)| (band.0..=band.1).contains(*f))
            .map(|(f, p)| (f.log10(), 10.0 * p.log10()))
            .collect();
    line_fit(&pts)
}

/// How the noise rises above its floor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shaping {
    /// Slope in dB per decade, and the line's level at 1 Hz in dB.
    pub slope: f64,
    pub at_1hz: f64,
    /// Frequencies the line was fitted to.
    pub band: (f64, f64),
    /// Lowest noise density, V²/Hz.
    pub floor: f64,
}

/// Slope of the shaped noise. A real board has a white noise floor that hides the shaping at low
/// frequencies, so the line is fitted only where the noise is 10 dB or more above that floor, up to
/// 6 kHz, where the loop's own response starts to flatten the curve. Harmonics of the input are
/// left out.
pub fn shaping(s: &Spectrum, sine: Option<f64>) -> Option<Shaping> {
    const TOP: f64 = 6000.0;
    let mut noise = Spectrum::default();
    for (&f, &p) in s.f.iter().zip(&s.p) {
        let harmonic = sine.is_some_and(|f0| f > 0.5 * f0 && (f - (f / f0).round() * f0).abs() < 5.0);
        if (50.0..=TOP).contains(&f) && !harmonic {
            noise.f.push(f);
            noise.p.push(p);
        }
    }
    let b = log_bins(&noise);
    // Two bins at a time: single ones at low frequencies hold too few points to trust.
    let floor = b.p.windows(2).map(|w| (w[0] + w[1]) / 2.0).fold(f64::MAX, f64::min);
    let first = b.p.iter().rposition(|p| *p < 10.0 * floor).map_or(0, |i| i + 1);
    let (f, p) = (&b.f[first..], &b.p[first..]);
    let band = (*f.first()?, *f.last()?);
    if band.1 < 2.0 * band.0 {
        return None;
    }
    let pts: Vec<_> = f.iter().zip(p).map(|(f, p)| (f.log10(), 10.0 * p.log10())).collect();
    let (slope, at_1hz) = line_fit(&pts)?;
    Some(Shaping { slope, at_1hz, band, floor })
}

/// Least-squares line: (slope, intercept).
pub fn line_fit(pts: &[(f64, f64)]) -> Option<(f64, f64)> {
    let n = pts.len() as f64;
    if pts.len() < 2 {
        return None;
    }
    let (mx, my) = (
        pts.iter().map(|p| p.0).sum::<f64>() / n,
        pts.iter().map(|p| p.1).sum::<f64>() / n,
    );
    let sxx: f64 = pts.iter().map(|p| (p.0 - mx).powi(2)).sum();
    if sxx < 1e-12 {
        return None;
    }
    let k = pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>() / sxx;
    Some((k, my - k * mx))
}

/// sinc3 filter and decimation. Returns times (filter centre) and volts.
pub fn sinc3(volts: &[f64], t: &[f64], osr: usize) -> (Vec<f64>, Vec<f64>) {
    let box1 = vec![1.0 / osr as f64; osr];
    let h = convolve(&convolve(&box1, &box1), &box1);
    let mid = h.len() / 2;
    let (mut ty, mut y) = (Vec::new(), Vec::new());
    let mut s = 0;
    while s + h.len() <= volts.len() {
        y.push(h.iter().zip(&volts[s..]).map(|(a, b)| a * b).sum());
        ty.push(t[s + mid]);
        s += osr;
    }
    (ty, y)
}

/// How much the sinc3 filter lowers a sine of frequency `f` (1 = not at all).
pub fn sinc3_gain(f: f64, osr: usize, fclk: f64) -> f64 {
    let x = PI * f / fclk;
    ((osr as f64 * x).sin() / (osr as f64 * x.sin())).powi(3)
}

fn convolve(a: &[f64], b: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0; a.len() + b.len() - 1];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            out[i + j] += x * y;
        }
    }
    out
}

/// Input sine below 200 Hz, or `None` for a constant input.
pub fn find_sine(s: &Spectrum) -> Option<f64> {
    let i = (0..s.f.len())
        .filter(|&i| s.f[i] > 5.0 && s.f[i] < 200.0)
        .max_by(|&a, &b| s.p[a].total_cmp(&s.p[b]))?;
    let df = s.f.get(1)? - s.f[0];
    let power: f64 = s.p[i.saturating_sub(2)..(i + 3).min(s.p.len())].iter().sum::<f64>() * df;
    // Hum on a constant input stays below a 0.1 V sine.
    (power > 0.1f64.powi(2) / 2.0).then_some(s.f[i])
}

/// Least-squares model of the filtered output: level, slow drift and, if present, the input sine.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fit {
    pub offset: f64,
    pub drift: f64,
    pub freq: Option<f64>,
    pub sin: f64,
    pub cos: f64,
    pub rms: f64,
    t0: f64,
    span: f64,
}

impl Fit {
    pub fn at(&self, t: f64) -> f64 {
        let w = 2.0 * PI * self.freq.unwrap_or(0.0) * t;
        self.offset + self.drift * (t - self.t0) / self.span + self.sin * w.sin() + self.cos * w.cos()
    }
    pub fn amplitude(&self) -> f64 {
        self.sin.hypot(self.cos)
    }
}

/// Fit with the sine frequency given.
pub fn fit_at(t: &[f64], y: &[f64], f: Option<f64>) -> Fit {
    let n = t.len();
    let t0 = t.iter().sum::<f64>() / n as f64;
    let span = (t[n - 1] - t[0]).max(1e-12);
    let m = if f.is_some() { 4 } else { 2 };
    let row = |t: f64| {
        let w = 2.0 * PI * f.unwrap_or(0.0) * t;
        [1.0, (t - t0) / span, w.sin(), w.cos()]
    };
    let mut a = [[0.0; 5]; 4];
    for (&t, &y) in t.iter().zip(y) {
        let r = row(t);
        for i in 0..m {
            for j in 0..m {
                a[i][j] += r[i] * r[j];
            }
            a[i][4] += r[i] * y;
        }
    }
    let c = solve(a, m);
    let sse: f64 = t
        .iter()
        .zip(y)
        .map(|(&t, &y)| {
            let r = row(t);
            (y - (0..m).map(|i| r[i] * c[i]).sum::<f64>()).powi(2)
        })
        .sum();
    Fit {
        offset: c[0],
        drift: c[1],
        freq: f,
        sin: c[2],
        cos: c[3],
        rms: (sse / (n.saturating_sub(m).max(1)) as f64).sqrt(),
        t0,
        span,
    }
}

fn solve(mut a: [[f64; 5]; 4], m: usize) -> [f64; 4] {
    for i in 0..m {
        let p = (i..m).max_by(|&x, &y| a[x][i].abs().total_cmp(&a[y][i].abs())).unwrap();
        a.swap(i, p);
        if a[i][i].abs() < 1e-300 {
            continue;
        }
        for r in 0..m {
            if r != i {
                let k = a[r][i] / a[i][i];
                for c in i..5 {
                    a[r][c] -= k * a[i][c];
                }
            }
        }
    }
    let mut x = [0.0; 4];
    for i in 0..m {
        x[i] = if a[i][i].abs() < 1e-300 { 0.0 } else { a[i][4] / a[i][i] };
    }
    x
}

/// Fits the filtered output, refining the sine frequency around the FFT peak.
pub fn fit(t: &[f64], y: &[f64], f0: Option<f64>) -> Fit {
    let Some(mut f0) = f0 else { return fit_at(t, y, None) };
    let step = 1.0 / (t[t.len() - 1] - t[0]).max(1e-9);
    let mut span = 2.0; // Hz at first, then a shrinking fraction of the resolution
    let mut unit = 1.0;
    for _ in 0..6 {
        let n = if unit == 1.0 { ((4.0 / step).ceil() as usize * 2).clamp(40, 400) } else { 20 };
        let best = (0..=n)
            .map(|i| f0 + (2.0 * i as f64 / n as f64 - 1.0) * span * unit)
            .filter(|f| *f > 0.5)
            .map(|f| fit_at(t, y, Some(f)))
            .min_by(|a, b| a.rms.total_cmp(&b.rms));
        if let Some(b) = best {
            f0 = b.freq.unwrap();
        }
        (span, unit) = if unit == 1.0 { (1.0, step) } else { (span / 8.0, step) };
    }
    fit_at(t, y, Some(f0))
}

/// Effective bits from the rms error left after the fit, relative to full scale.
pub fn effective_bits(rms: f64, full_scale: f64) -> f64 {
    (full_scale / (rms * 12f64.sqrt())).log2()
}

/// Exact input frequency, found once on the cleanest data (OSR 256).
pub fn refine(volts: &[f64], t: &[f64], sine: Option<f64>) -> Option<f64> {
    let f = sine?;
    let (ty, y) = sinc3(volts, t, 256);
    if y.len() > 16 { fit(&ty, &y, Some(f)).freq } else { sine }
}

/// Effective bits at each ratio in `OSRS` (NaN when the capture is too short).
///
/// `sine` is the exact input frequency from `refine`.
pub fn enob(volts: &[f64], t: &[f64], sine: Option<f64>, full_scale: f64) -> Vec<f64> {
    OSRS.iter()
        .map(|&osr| {
            let (ty, y) = sinc3(volts, t, osr);
            if y.len() < 16 {
                return f64::NAN;
            }
            effective_bits(fit_at(&ty, &y, sine).rms, full_scale)
        })
        .collect()
}

/// Effective bits that linear theory predicts for this filter.
///
/// The model: the quantizer adds white noise of variance FS²/12 and the loop shapes it with
/// (1 - z^-1)^L. The result is one number per ratio because the output noise is that variance
/// times the energy of the combined impulse response. A real first-order loop can do a little
/// better, since its error is not white but sits in tones that often fall outside the band.
pub fn theory_bits(second_order: bool, osr: usize) -> f64 {
    let box1 = vec![1.0 / osr as f64; osr];
    let mut g = convolve(&convolve(&box1, &box1), &box1);
    for _ in 0..if second_order { 2 } else { 1 } {
        g = convolve(&g, &[1.0, -1.0]);
    }
    -0.5 * g.iter().map(|x| x * x).sum::<f64>().log2()
}

/// What the board's display shows: the number of ones in each window of 5000 clocks.
pub fn readings(volts: &[f64], full_scale: f64, window: usize) -> Vec<u32> {
    volts
        .chunks_exact(window)
        .map(|w| (w.iter().sum::<f64>() / full_scale).round() as u32)
        .collect()
}
