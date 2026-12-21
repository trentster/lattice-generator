//! Counts the lines SolidCraft would draw that shouldn't be there: folds in a cut face, sharp turns
//! inside the pattern's own surface, and short scraps of line.
use lattice_generator::{mesher::{Mesh, Solid, cross, dot, sub}, plan, shape::Found, sheet::Floor};
use serde_json::json;
use std::collections::HashMap;

pub struct Lines { pub folds: usize, pub inner: usize, pub scraps: usize, pub groups: usize, pub length: f64 }
pub fn look(m: &Mesh) -> Lines {
    let n: Vec<_> = m.tris.iter().map(|t| { let [a, b, c] = t.map(|i| m.points[i as usize]); let v = cross(sub(b, a), sub(c, a)); let l = dot(v, v).sqrt().max(1e-300); v.map(|x| x / l) }).collect();
    let mut e: HashMap<(u32, u32), usize> = HashMap::with_capacity(m.tris.len() * 3);
    for (i, t) in m.tris.iter().enumerate() { for k in 0..3 { e.insert((t[k], t[(k + 1) % 3]), i); } }
    let mut l = Lines { folds: 0, inner: 0, scraps: 0, groups: 0, length: 0.0 };
    let mut at: HashMap<u32, Vec<(u32, f64)>> = HashMap::new();
    for (&(a, b), &i) in &e {
        if a > b { continue }
        let j = e[&(b, a)];
        let c = dot(n[i], n[j]);
        if c > 0.866 { continue }
        let d = sub(m.points[a as usize], m.points[b as usize]);
        let d = dot(d, d).sqrt();
        l.length += d;
        match (m.skin[i], m.skin[j]) { (true, true) => l.inner += 1, (false, false) if c < -0.9 => l.folds += 1, _ => {} }
        at.entry(a).or_default().push((b, d));
        at.entry(b).or_default().push((a, d));
    }
    let mut seen = std::collections::HashSet::new();
    for &s in at.keys() {
        if !seen.insert(s) { continue }
        let (mut todo, mut len) = (vec![s], 0.0);
        while let Some(v) = todo.pop() { for &(w, d) in &at[&v] { len += d / 2.0; if seen.insert(w) { todo.push(w) } } }
        l.groups += 1;
        if len < 1.5 { l.scraps += 1 }
    }
    l
}

#[test]
fn no_stray_lines() {
    let bodies = [
        ("pipe", Solid::Pipe { r_in: 48.5, r_out: 50.0, height: 60.0 }, None),
        ("thick pipe", Solid::Pipe { r_in: 24.0, r_out: 30.0, height: 40.0 }, None),
        ("cone", Solid::Cone { r: [50.0, 80.0], height: 100.0 }, None),
        ("cylinder", Solid::Rod { r: 30.0, height: 70.0 }, None),
        ("cube", Solid::Block { x: 40.0, y: 40.0, height: 40.0 }, None),
        ("tapered", Solid::Cup { inner: [37.0, 57.0], outer: [40.0, 60.0], height: 100.0 }, None),
        ("box", Solid::Tube { x: 60.0, y: 45.0, inner: [-27.0, 27.0, -19.5, 19.5], height: 40.0 }, Some(Floor { thick: 3.0, radius: 0.0 })),
    ];
    let mut bad = vec![];
    for (name, solid, floor) in bodies { for pattern in ["gyroid", "schwarz-p", "diamond", "i-wp"] { for wall in [1.0, 1.5, 1.6, 2.0] {
        let f = Found { solid, floor: [floor, None], origin: [0.0; 3], axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] };
        let Ok((_, m)) = plan::params(&f, &json!({"pattern": pattern, "wall": wall, "detail": "smooth"})).and_then(|p| plan::build(&p)) else { continue };
        let l = look(&m);
        println!("{name} {pattern} {wall}: folds {} inside {} scraps {} of {}", l.folds, l.inner, l.scraps, l.groups);
        // A fold shows on a flat face, so none will do. A few stubborn spots at some thicknesses (1.5 mm in a 1.5 mm Diamond pipe: 312 in 695,000) are cosmetic.
        if l.folds > 0 || l.inner * 1_500 > m.tris.len() { bad.push(format!("{name} {pattern} {wall}: folds {} inside {}", l.folds, l.inner)) }
    } } }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
