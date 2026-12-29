//! Command line version, mainly to cross-check against the original Python script.
//!   sdscope-cli capture.sr second|first      analyze a capture
//!   sdscope-cli simulate out.sr second|first [seconds] [clock]   write a simulated capture
//!   sdscope-cli report folder second.sr first.sr   write the report figures and tables
use sdscope::export::Origin;
use sdscope::{analyze, bits, bits::Order, capture, dsp, export, sim};
use std::path::Path;

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| a.get(i).map(String::as_str).unwrap_or("");
    let order = |s: &str| if s == "first" { Order::First } else { Order::Second };
    if arg(0) == "simulate" {
        let p = sim::Params {
            order: order(arg(2)),
            seconds: arg(3).parse().unwrap_or(10.0),
            ..Default::default()
        };
        let r = sim::run(&p);
        let clk = arg(4) == "clock";
        let f = std::fs::File::create(arg(1)).map_err(|e| e.to_string())?;
        let names: &[&str] = if clk { &["D0", "D1"] } else { &["D0"] };
        return capture::write_sr(f, 1e6, names, &sim::sample(&r.bits, 1e6, clk));
    }
    if arg(0) == "report" {
        let one = |path: &str, o| -> Result<_, String> {
            let cap = capture::read(Path::new(path))?;
            let origin = if cap.simulated { Origin::SimulatedFile } else { Origin::Board };
            Ok((analyze(&bits::extract(&cap, Default::default())?, o), origin))
        };
        let (s, f) = (one(arg(2), Order::Second)?, one(arg(3), Order::First)?);
        let sims = [Order::Second, Order::First].map(|order| {
            let p = sim::Params { order, ..Default::default() };
            let r = sim::run(&p);
            (p, analyze(&r.bits, order), r)
        });
        let entry = |order, origin, source, a| export::Entry { order, origin, source, a };
        let report = export::Report {
            entries: vec![
                entry(Order::Second, s.1, arg(2), &s.0),
                entry(Order::Second, Origin::Simulator, "simulation", &sims[0].1),
                entry(Order::First, f.1, arg(3), &f.0),
                entry(Order::First, Origin::Simulator, "simulation", &sims[1].1),
            ],
            points: &[],
            target: 0.01,
            sims: sims.iter().map(|s| (s.0, &s.2)).collect(),
        };
        println!("{}", export::save(Path::new(arg(1)), &report)?.join(" "));
        return Ok(());
    }
    let t = std::time::Instant::now();
    let cap = capture::read(Path::new(arg(0)))?;
    let read = t.elapsed();
    let b = bits::extract(&cap, Default::default())?;
    let r = analyze(&b, order(arg(1)));
    println!("{}  ({} bits, {:.1} s, worst fit {:.2})", b.used, r.bits, r.seconds, b.worst_fit);
    println!("clock {:.2} Hz   mean {:.4} V   input {:?}", r.fclk, r.mean, r.sine);
    match r.shaping {
        Some(s) => println!(
            "slope {:.2} dB/decade, {:.0} to {:.0} Hz, noise floor {:.1} dB",
            s.slope,
            s.band.0,
            s.band.1,
            10.0 * s.floor.log10()
        ),
        None => println!("slope: the noise does not rise clearly above its floor"),
    }
    println!("OSR  {:?}", dsp::OSRS);
    println!("bits {}", r.enob.iter().map(|x| format!("{x:.2}")).collect::<Vec<_>>().join("  "));
    println!("display {:?}", &r.readings[..r.readings.len().min(6)]);
    b.warnings.iter().for_each(|w| println!("! {w}"));
    eprintln!("read {read:?}, total {:?}", t.elapsed());
    Ok(())
}
