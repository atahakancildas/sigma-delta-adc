//! Readings against a multimeter: error, offset, gain and nonlinearity.

use crate::bits::Order;
use crate::dsp::line_fit;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub order: Order,
    /// Input measured with the multimeter, V.
    pub input: f64,
    /// Board display or capture average, V.
    pub reading: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Summary {
    pub count: usize,
    /// Largest error with its sign, V.
    pub worst: f64,
    pub worst_at: f64,
    pub offset: f64,
    /// Relative gain error (0.01 = 1 %).
    pub gain: f64,
    /// Largest distance from the best straight line, V.
    pub inl: f64,
}

pub fn summarize(points: &[Point], order: Order) -> Option<Summary> {
    let pts: Vec<(f64, f64)> =
        points.iter().filter(|p| p.order == order).map(|p| (p.input, p.reading)).collect();
    let worst = pts.iter().max_by(|a, b| (a.1 - a.0).abs().total_cmp(&(b.1 - b.0).abs()))?;
    let mut s = Summary {
        count: pts.len(),
        worst: worst.1 - worst.0,
        worst_at: worst.0,
        ..Default::default()
    };
    // Two points always lie on a line, so nonlinearity needs a third.
    if pts.len() >= 3 {
        if let Some((k, c)) = line_fit(&pts) {
            s.gain = k - 1.0;
            s.offset = c;
            s.inl = pts.iter().map(|(x, y)| (y - (k * x + c)).abs()).fold(0.0, f64::max);
        }
    }
    Some(s)
}

/// (input, error) of repeated readings at one input, averaged, so that a line can join them.
pub fn averaged(sorted: &[(f64, f64)]) -> Vec<(f64, f64)> {
    sorted
        .chunk_by(|a, b| (a.0 - b.0).abs() < 1e-9)
        .map(|c| (c[0].0, c.iter().map(|p| p.1).sum::<f64>() / c.len() as f64))
        .collect()
}

pub fn to_csv(points: &[Point]) -> String {
    let mut s = String::from("order,input_V,reading_V,error_mV\n");
    for p in points {
        s += &format!(
            "{},{:.4},{:.4},{:.1}\n",
            if p.order == Order::Second { 2 } else { 1 },
            p.input,
            p.reading,
            (p.reading - p.input) * 1e3
        );
    }
    s
}

pub fn from_csv(text: &str) -> Vec<Point> {
    text.lines()
        .filter_map(|l| {
            let mut c = l.split(',').map(|x| x.trim().parse::<f64>());
            let order = if c.next()?.ok()? == 1.0 { Order::First } else { Order::Second };
            Some(Point { order, input: c.next()?.ok()?, reading: c.next()?.ok()? })
        })
        .collect()
}
