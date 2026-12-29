use sdscope::accuracy::{Point, from_csv, summarize, to_csv};
use sdscope::bits::Order;
use sdscope::{analyze, export, sim};

fn points() -> Vec<Point> {
    // Reading = 1.002 * input + 3 mV, except one point that is 5 mV high.
    [1.0, 2.0, 3.0, 4.0]
        .map(|x| Point { order: Order::Second, input: x, reading: 1.002 * x + 0.003 + if x == 3.0 { 0.005 } else { 0.0 } })
        .to_vec()
}

#[test]
fn accuracy_summary() {
    let s = summarize(&points(), Order::Second).unwrap();
    assert_eq!(s.count, 4);
    assert!((s.worst - 0.014).abs() < 1e-9 && s.worst_at == 3.0);
    assert!((s.gain - 0.0025).abs() < 1e-9, "{}", s.gain);
    assert!((s.inl - 0.0035).abs() < 1e-9, "{}", s.inl);
    assert!(summarize(&points(), Order::First).is_none());
    let back = from_csv(&to_csv(&points()));
    assert_eq!(back.len(), 4);
    assert!((back[2].reading - 3.014).abs() < 1e-9);
}

#[test]
fn report_files_are_written() {
    let dir = std::env::temp_dir().join(format!("sdscope-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = sim::Params { seconds: 2.0, ..Default::default() };
    let r = sim::run(&p);
    let a = analyze(&r.bits, p.order);
    let report = export::Report {
        entries: vec![export::Entry { order: p.order, origin: export::Origin::Simulator, source: "simulation", a: &a }],
        points: &points(),
        target: 0.01,
        sims: vec![(p, &r)],
    };
    let names = export::save(&dir, &report).unwrap();
    assert_eq!(names, ["noise_shaping", "integrators_second", "accuracy"]);
    for n in names {
        assert!(std::fs::read(dir.join(format!("{n}.pdf"))).unwrap().starts_with(b"%PDF"));
        assert!(std::fs::read(dir.join(format!("{n}.png"))).unwrap().starts_with(b"\x89PNG"));
        let svg = std::fs::read_to_string(dir.join(format!("{n}.svg"))).unwrap();
        assert!(!svg.contains("NaN") && !svg.contains("inf"));
    }
    let tex = std::fs::read_to_string(dir.join("results.tex")).unwrap();
    assert!(tex.contains("Second order, simulated & "));
    std::fs::remove_dir_all(&dir).unwrap();
}
