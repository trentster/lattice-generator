//! Random bodies and settings, start to finish: every mesh must be closed, inside its body and in
//! one piece, with a believable volume; plain holes must take out exactly their own volume.
use lattice_generator::{mesher::{self, Solid}, pattern, plan, shape::Found, sheet::Floor};
use serde_json::json;
use std::collections::HashMap;
use std::f64::consts::PI;

struct Dice(u64);
impl Dice {
    fn of(&mut self, lo: f64, hi: f64) -> f64 { self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); lo + (hi - lo) * ((self.0 >> 33) as f64 / (1u64 << 31) as f64) }
    fn log(&mut self, lo: f64, hi: f64) -> f64 { self.of(lo.ln(), hi.ln()).exp() }
    fn yes(&mut self, p: f64) -> bool { self.of(0.0, 1.0) < p }
}

fn body(k: usize, r: &mut Dice) -> Found {
    let height = r.log(5.0, 200.0);
    let solid = match k % 6 {
        0 => Solid::Block { x: r.log(4.0, 200.0), y: r.log(4.0, 200.0), height },
        1 => { let a = r.log(5.0, 120.0); Solid::Pipe { r_in: a * r.of(0.3, 0.96), r_out: a, height } }
        2 => Solid::Rod { r: r.log(3.0, 90.0), height },
        3 => { let (a, b) = (r.log(5.0, 120.0), r.log(5.0, 120.0)); Solid::Cup { inner: [a * r.of(0.4, 0.95), b * r.of(0.4, 0.95)], outer: [a, b], height } }
        4 => Solid::Cone { r: [r.log(2.0, 90.0), r.log(2.0, 90.0)], height },
        _ => { let (x, y) = (r.log(8.0, 200.0), r.log(8.0, 200.0)); let mut w = || r.of(0.03, 0.2) * x.min(y); Solid::Tube { x, y, inner: [w() - x / 2.0, x / 2.0 - w(), w() - y / 2.0, y / 2.0 - w()], height } }
    };
    let mut floor = [None; 2];
    if k % 2 == 1 && r.yes(0.6) {
        let end = r.yes(0.3) as usize;
        let radius = match solid { Solid::Pipe { r_out, .. } => r_out, Solid::Cup { outer, .. } => outer[end] * r.of(0.9, 1.1), _ => 0.0 };
        floor[end] = Some(Floor { thick: r.of(0.5, 6.0), radius });
    }
    Found { solid, floor, origin: [0.0; 3], axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] }
}

fn check(m: &mesher::Mesh, f: &Found, what: &str) -> f64 {
    assert!(m.pieces == 1 && !m.tris.is_empty(), "pieces {what}");
    let mut edges: HashMap<(u32, u32), i32> = HashMap::with_capacity(m.tris.len() * 3);
    let mut vol = 0.0;
    let mut used = vec![false; m.points.len()];
    for t in &m.tris {
        for i in 0..3 { *edges.entry((t[i], t[(i + 1) % 3])).or_default() += 1; used[t[i] as usize] = true }
        let [a, b, c] = t.map(|i| m.points[i as usize]);
        vol += mesher::dot(a, mesher::cross(b, c)) / 6.0;
    }
    for (&(a, b), n) in &edges { assert!(*n == 1 && edges.contains_key(&(b, a)), "open edge {:?} {:?} {what}", m.points[a as usize], m.points[b as usize]) }
    // As the file stores them (f32 metres), distinct vertices must stay distinct.
    let mut seen: HashMap<[u32; 3], usize> = HashMap::new();
    for (i, p) in m.points.iter().enumerate() { if used[i] { assert!(seen.insert(p.map(|c| ((c / 1000.0) as f32 + 0.0).to_bits()), i).is_none(), "merged vertices {p:?} {what}") } }
    let below = f.floor[0].map_or(0.0, |x| x.thick);
    let above = f.solid.height() + f.floor[1].map_or(0.0, |x| x.thick);
    for (i, p) in m.points.iter().enumerate() {
        if !used[i] { continue }
        assert!(p[2] >= -below - 1e-6 && p[2] <= above + 1e-6, "outside {what}");
        if p[2] < 0.0 || p[2] > f.solid.height() { continue }
        let (r, t) = (p[0].hypot(p[1]), p[2] / f.solid.height());
        let at = |v: [f64; 2]| v[0] + (v[1] - v[0]) * t;
        let middle = (p[2] == 0.0 && f.floor[0].is_some()) || (p[2] == f.solid.height() && f.floor[1].is_some());
        let ok = match f.solid {
            Solid::Block { x, y, .. } | Solid::Tube { x, y, .. } => p[0].abs() <= x / 2.0 + 1e-6 && p[1].abs() <= y / 2.0 + 1e-6,
            Solid::Pipe { r_in, r_out, .. } => (middle || r >= r_in - 1e-6) && r <= r_out + 1e-6,
            Solid::Cup { inner, outer, .. } => (middle || r >= at(inner) - 1e-6) && r <= at(outer) + 1e-6,
            Solid::Rod { r: a, .. } => r <= a + 1e-6,
            Solid::Cone { r: a, .. } => r <= at(a) + 1e-6,
        };
        assert!(ok, "outside {p:?} {what}");
    }
    let floors: f64 = f.floor.iter().flatten().map(|x| match f.solid { Solid::Tube { x: a, y: b, .. } => a * b * x.thick, _ => PI * (x.radius.max(match f.solid { Solid::Cup { outer, .. } => outer[0].max(outer[1]), _ => 0.0 })).powi(2) * x.thick }).sum();
    assert!(vol > 0.0 && vol < (f.solid.volume() + floors) * 1.001, "volume {vol} {what}");
    vol
}

fn ends(r: &mut Dice) -> serde_json::Value { json!({"top": r.yes(0.5), "top_height": r.of(0.4, 4.0), "bottom": r.yes(0.5), "bottom_height": r.of(0.4, 4.0)}) }

/// `ONLY=125` runs one round; `PART=0/2` every second one from 0.
#[test]
fn every_lattice_is_closed() {
    let pick = |k: &str| std::env::var(k).ok();
    let only = pick("ONLY").map(|x| x.parse::<usize>().unwrap());
    let part = pick("PART").map_or((0, 1), |x| { let (a, b) = x.split_once('/').unwrap(); (a.parse().unwrap(), b.parse::<usize>().unwrap()) });
    let (mut made, mut refused, mut failed) = (0, 0, 0);
    for round in (0..420).filter(|r| only.map_or(r % part.1 == part.0, |o| o == *r)) {
        let mut r = Dice(pick("SEED").map_or(7, |x| x.parse().unwrap()) + 1_000_003 * round as u64);
        for _ in 0..4 { r.yes(0.5); }
        let f = body(round, &mut r);
        let p = pattern::ALL[(r.of(0.0, 4.0) as usize).min(3)];
        let cell = r.log(1.5, 60.0);
        let mut v = ends(&mut r);
        v["pattern"] = json!(p.id());
        v["cell"] = json!(cell);
        v["wall"] = json!(cell * r.of(0.03, p.max_wall() * 0.98 * f.solid.narrowing()));
        v["min_wall"] = json!((v["wall"].as_f64().unwrap() * 0.5).max(0.1));
        v["detail"] = json!(["draft", "smooth", "smooth", "fine"][round / 6 % 4]);
        match plan::make(&f, &v) {
            Ok(m) => { if std::panic::catch_unwind(|| check(&m.mesh, &f, &format!("{round} {f:?} {v}"))).is_err() { failed += 1 } made += 1 }
            Err(e) => { if pick("SHOW").is_some() && !e.1.contains("too small") { println!("{round} {} {} {e:?}", f.describe(), p.name()) } refused += 1 }
        }
    }
    println!("organic: {made} made, {failed} of them bad, {refused} refused");
    assert!(failed == 0 && (made > 200 / part.1 || only.is_some()));
}

/// The same random bodies with their solid ends taken away: the lattice must still be one piece.
#[test]
fn every_lattice_holds_by_itself() {
    let part = std::env::var("PART").map_or((0, 1), |x| { let (a, b) = x.split_once('/').unwrap(); (a.parse().unwrap(), b.parse::<usize>().unwrap()) });
    let (mut made, mut bridges, mut bad) = (0, 0, vec![]);
    for round in (0..420).filter(|r| r % part.1 == part.0) {
        let mut r = Dice(23 + 1_000_003 * round as u64);
        for _ in 0..4 { r.yes(0.5); }
        let f = body(round, &mut r);
        let p = pattern::ALL[(r.of(0.0, 4.0) as usize).min(3)];
        let cell = r.log(3.0, 60.0);
        let mut v = ends(&mut r);
        v["pattern"] = json!(p.id());
        v["cell"] = json!(cell);
        v["wall"] = json!(cell * r.of(0.03, p.max_wall() * 0.98 * f.solid.narrowing()));
        v["min_wall"] = json!((v["wall"].as_f64().unwrap() * 0.5).max(0.1));
        v["detail"] = json!("draft");
        let Ok(p) = plan::params(&f, &v) else { continue };
        let start = std::time::Instant::now();
        let built = plan::build(&p);
        if start.elapsed().as_secs() > 30 { println!("{round} took {:.0} s: {} {v}", start.elapsed().as_secs_f64(), f.describe()) }
        let Ok((q, _)) = built else { continue };
        made += 1;
        let b = mesher::build(&plan::bare(&q));
        if b.pieces == 1 && b.lost < 0.03 { continue }
        if plan::bridged(&q) { bridges += 1 } else { bad.push(format!("{round}: {} pieces, lost {:.3}, {} {v}", b.pieces, b.lost, f.describe())) }
    }
    println!("by itself: {made} made, {bridges} short bridges, {} bad", bad.len());
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn every_grille_is_closed() {
    let mut r = Dice(11);
    let (mut made, mut refused, mut webs) = (0, 0, 0);
    for round in 0..2000 {
        let f = body(round, &mut r);
        let p = pattern::SIMPLE[(round / 6) % 4];
        let mut v = ends(&mut r);
        v["pattern"] = json!(p.id());
        if r.yes(0.8) { v["hole"] = json!(r.log(1.0, 40.0)) }
        v["gap"] = json!(r.of(0.6, 6.0));
        v["strand"] = json!(r.of(0.6, 6.0));
        v["shuffle"] = json!(round);
        v["border"] = json!(r.of(0.0, 8.0));
        v["min_wall"] = json!(0.4);
        let what = format!("{round} {f:?} {v}");
        match plan::make(&f, &v) {
            Ok(m) => {
                let vol = check(&m.mesh, &f, &what);
                if let Solid::Block { x, y, height } = f.solid {
                    let hole = v["hole"].as_f64().unwrap_or_else(|| plan::suggest_hole(&f));
                    let one = match p { pattern::Pattern::Round => PI / 4.0, pattern::Pattern::Square => 1.0, _ => 3f64.sqrt() / 2.0 } * hole * hole * x.min(y).min(height);
                    let n = (x * y * height - vol) / one;
                    assert!((n - n.ceil()).abs().min((n - n.round()).abs()) < 0.008 * n.max(1.0) && n > 0.5, "{n} holes {what}");
                }
                made += 1;
                webs += (p == pattern::Pattern::Voronoi) as usize;
            }
            Err(e) => { if std::env::var("SHOW").is_ok() { println!("{round} {} {} hole {} {e:?}", f.describe(), p.name(), v["hole"]) } refused += 1 }
        }
    }
    println!("holes: {made} made, {webs} of them Voronoi, {refused} refused");
    assert!(made > 900 && webs > 150);
}
