//! Reading logic-analyzer files: PulseView sessions (.sr), PulseView CSV and Saleae CSV.
//!
//! A capture is kept as a list of level changes per channel, not as raw samples. Ten seconds at
//! 1 MHz is ten million samples but only a few hundred thousand changes.

use std::io::{Read, Write};
use std::path::Path;

/// One logic channel: its first level and every sample index where the level flips.
#[derive(Clone, Debug, Default)]
pub struct Channel {
    pub name: String,
    pub first: bool,
    pub edges: Vec<u64>,
}

impl Channel {
    /// Level just after edge number `i` (0-based).
    pub fn level_after(&self, i: usize) -> bool {
        self.first ^ (i % 2 == 0)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Capture {
    pub rate: f64,
    pub samples: u64,
    pub channels: Vec<Channel>,
    /// Written by the simulator, so results must not be called measurements.
    pub simulated: bool,
}

impl Capture {
    pub fn seconds(&self) -> f64 {
        self.samples as f64 / self.rate
    }
}

pub fn read(path: &Path) -> Result<Capture, String> {
    let data = std::fs::read(path).map_err(|e| format!("Cannot open the file: {e}"))?;
    read_bytes(&data)
}

pub fn read_bytes(data: &[u8]) -> Result<Capture, String> {
    let cap = if data.starts_with(b"PK") { read_sr(data)? } else { read_csv(data)? };
    if cap.samples < 1000 {
        return Err("The capture is too short.".into());
    }
    Ok(cap)
}

fn parse_rate(s: &str) -> Option<f64> {
    let s = s.trim();
    let end = s.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(s.len());
    let num: f64 = s[..end].parse().ok()?;
    let mult = match s[end..].trim_start().chars().next() {
        Some('k') | Some('K') => 1e3,
        Some('M') => 1e6,
        Some('G') => 1e9,
        _ => 1.0,
    };
    Some(num * mult).filter(|r| *r > 0.0)
}

fn read_sr(data: &[u8]) -> Result<Capture, String> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(data))
        .map_err(|e| format!("Damaged file: {e}"))?;
    let mut meta = String::new();
    match z.by_name("metadata") {
        Ok(mut f) => f.read_to_string(&mut meta).map_err(|e| e.to_string())?,
        Err(_) => {
            return Err("This is not a PulseView session. From Saleae Logic, export the \
                        capture as CSV and open that."
                .into());
        }
    };
    let get = |key: &str| {
        meta.lines().find_map(|l| {
            let (k, v) = l.split_once('=')?;
            (k.trim() == key).then(|| v.trim().to_string())
        })
    };
    let rate = get("samplerate").and_then(|s| parse_rate(&s)).ok_or("No sample rate in the file.")?;
    let unit: usize = get("unitsize").and_then(|s| s.parse().ok()).unwrap_or(1).max(1);
    let base = get("capturefile").ok_or("The file holds no logic data.")?;

    // probeN=Name, where N is the bit position + 1.
    let mut channels = Vec::new();
    let mut bits = Vec::new();
    for l in meta.lines() {
        if let Some((k, v)) = l.split_once('=') {
            if let Some(n) = k.trim().strip_prefix("probe").and_then(|n| n.parse::<usize>().ok()) {
                if n >= 1 && n <= unit * 8 {
                    bits.push(n - 1);
                    channels.push(Channel { name: v.trim().to_string(), ..Default::default() });
                }
            }
        }
    }
    if channels.is_empty() {
        for b in 0..unit * 8 {
            bits.push(b);
            channels.push(Channel { name: format!("D{b}"), ..Default::default() });
        }
    }

    // logic-1, or logic-1-1, logic-1-2, ... in numeric order.
    let mut parts: Vec<(u64, String)> = z
        .file_names()
        .filter_map(|n| {
            let n = n.ok()?;
            let rest = n.strip_prefix(base.as_str())?;
            let num = if rest.is_empty() { 0 } else { rest.strip_prefix('-')?.parse().ok()? };
            Some((num, n.to_string()))
        })
        .collect();
    parts.sort();

    let mut scan = Scanner::new(bits, unit);
    let mut buf = Vec::new();
    for (_, name) in parts {
        buf.clear();
        z.by_name(&name)
            .and_then(|mut f| f.read_to_end(&mut buf).map_err(Into::into))
            .map_err(|e| format!("Damaged file: {e}"))?;
        scan.push(&buf, &mut channels);
    }
    let simulated = get("source").is_some_and(|s| s == SIMULATED);
    Ok(Capture { rate, samples: scan.pos, channels, simulated })
}

/// Turns packed logic samples into per-channel edge lists. Also used for streamed data.
pub struct Scanner {
    bits: Vec<usize>,
    unit: usize,
    last: Option<Vec<u8>>,
    pub pos: u64,
}

impl Scanner {
    pub fn new(bits: Vec<usize>, unit: usize) -> Self {
        Self { bits, unit, last: None, pos: 0 }
    }

    pub fn push(&mut self, data: &[u8], channels: &mut [Channel]) {
        let u = self.unit;
        for s in data.chunks_exact(u) {
            match &mut self.last {
                None => {
                    for (c, b) in channels.iter_mut().zip(&self.bits) {
                        c.first = s[b / 8] >> (b % 8) & 1 == 1;
                    }
                    self.last = Some(s.to_vec());
                }
                Some(last) if last.as_slice() != s => {
                    for (c, b) in channels.iter_mut().zip(&self.bits) {
                        if (last[b / 8] ^ s[b / 8]) >> (b % 8) & 1 == 1 {
                            c.edges.push(self.pos);
                        }
                    }
                    last.copy_from_slice(s);
                }
                _ => {}
            }
            self.pos += 1;
        }
    }
}

fn read_csv(data: &[u8]) -> Result<Capture, String> {
    let text = String::from_utf8_lossy(data);
    let text = text.trim_start_matches('\u{feff}');
    let mut rate = None;
    let mut header = "";
    let mut rows = text.lines().peekable();
    while let Some(l) = rows.peek() {
        let l = l.trim();
        if l.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.') {
            break;
        }
        let low = l.to_ascii_lowercase();
        if let Some(i) = low.find("samplerate") {
            rate = parse_rate(l[i + 10..].trim_start_matches([':', '=', ' ']));
        }
        header = l;
        rows.next();
    }
    let by_change = header.to_ascii_lowercase().contains("time");
    let names: Vec<String> =
        header.split(',').map(|s| s.trim().trim_matches('"').to_string()).collect();

    let first_row = rows.peek().ok_or("The CSV file holds no samples.")?;
    let n = first_row.split(',').count() - by_change as usize;
    if n == 0 {
        return Err("The CSV file has no logic columns.".into());
    }
    let mut channels: Vec<Channel> = (0..n)
        .map(|i| Channel {
            name: names
                .get(i + by_change as usize)
                .filter(|s| !s.is_empty() && !s.starts_with([';', '#']))
                .cloned()
                .unwrap_or(format!("D{i}")),
            ..Default::default()
        })
        .collect();

    // Saleae writes one row per change with a time stamp; PulseView one row per sample.
    let rate = match (by_change, rate) {
        (true, _) => 100e6, // time stamps are placed on a 10 ns grid
        (false, Some(r)) => r,
        (false, None) => {
            return Err("The CSV file does not give its sample rate. Save the capture as .sr \
                        instead."
                .into());
        }
    };
    let (mut t0, mut pos, mut last) = (None, 0u64, vec![false; n]);
    for (i, row) in rows.enumerate() {
        let mut cols = row.split(',');
        if by_change {
            let Some(t) = cols.next().and_then(|c| c.trim().parse::<f64>().ok()) else { continue };
            pos = ((t - *t0.get_or_insert(t)) * rate).round() as u64;
        } else {
            pos = i as u64;
        }
        for ((c, l), v) in channels.iter_mut().zip(&mut last).zip(cols) {
            let v = v.trim().starts_with('1');
            if i == 0 {
                c.first = v;
            } else if v != *l {
                c.edges.push(pos);
            }
            *l = v;
        }
    }
    Ok(Capture { rate, samples: pos + 1, channels, simulated: false })
}

/// PulseView skips keys it does not know in this place.
const SIMULATED: &str = "sdscope simulation";

/// Writes a PulseView session, so simulated bitstreams can go through the same path as real ones.
pub fn write_sr(out: impl Write + std::io::Seek, rate: f64, names: &[&str], samples: &[u8]) -> Result<(), String> {
    let mut z = zip::ZipWriter::new(out);
    let opt = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut go = || -> Result<(), Box<dyn std::error::Error>> {
        z.start_file("version", opt)?;
        z.write_all(b"2")?;
        z.start_file("metadata", opt)?;
        let mut m = format!(
            "[global]\nsigrok version=0.5.2\nsource={SIMULATED}\n\n[device 1]\ncapturefile=logic-1\ntotal probes={}\n\
             samplerate={} Hz\ntotal analog=0\n",
            names.len(),
            rate
        );
        for (i, n) in names.iter().enumerate() {
            m += &format!("probe{}={}\n", i + 1, n);
        }
        m += "unitsize=1\n";
        z.write_all(m.as_bytes())?;
        for (i, c) in samples.chunks(4 << 20).enumerate() {
            z.start_file(format!("logic-1-{}", i + 1), opt)?;
            z.write_all(c)?;
        }
        Ok(())
    };
    go().map_err(|e| e.to_string())?;
    z.finish().map_err(|e| e.to_string())?;
    Ok(())
}
