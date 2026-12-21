//! Counts the lines SolidCraft would draw that shouldn't be there: folds in a cut face, sharp turns
//! inside the pattern's own surface, and short scraps of line. `lines [detail] [wall]`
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

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let detail = a.get(1).map_or("smooth", |s| s.as_str());
    let wall: f64 = a.get(2).map_or(1.6, |s| s.parse().unwrap());
    let bodies = [
        ("pipe", Solid::Pipe { r_in: 48.5, r_out: 50.0, height: 60.0 }, None),
        ("pipe 2", Solid::Pipe { r_in: 48.0, r_out: 50.0, height: 50.0 }, None),
        ("thick pipe", Solid::Pipe { r_in: 20.0, r_out: 30.0, height: 60.0 }, None),
        ("cone", Solid::Cone { r: [50.0, 80.0], height: 100.0 }, None),
        ("cylinder", Solid::Rod { r: 30.0, height: 70.0 }, None),
        ("cube", Solid::Block { x: 40.0, y: 40.0, height: 40.0 }, None),
        ("tapered", Solid::Cup { inner: [37.0, 57.0], outer: [40.0, 60.0], height: 100.0 }, None),
        ("box", Solid::Tube { x: 60.0, y: 45.0, inner: [-27.0, 27.0, -19.5, 19.5], height: 40.0 }, Some(Floor { thick: 3.0, radius: 0.0 })),
    ];
    let mut sum = [0; 4];
    for (name, solid, floor) in bodies { for pattern in ["gyroid", "schwarz-p", "diamond", "i-wp"] {
        let f = Found { solid, floor: [floor, None], origin: [0.0; 3], axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] };
        let t = std::time::Instant::now();
        let p = plan::params(&f, &json!({"pattern": pattern, "wall": wall, "detail": detail}));
        match p.and_then(|p| plan::build(&p)) {
            Ok((q, m)) => {
                let l = look(&m);
                for (s, x) in sum.iter_mut().zip([l.folds, l.inner, l.scraps, l.groups]) { *s += x }
                println!("{name:10} {pattern:9} cell {:4.1}: folds {:4} inside {:5} scraps {:5} of {:5}, {:7} tris, {:.1} s", q.cell, l.folds, l.inner, l.scraps, l.groups, m.tris.len(), t.elapsed().as_secs_f64());
            }
            Err(e) => println!("{name:10} {pattern:9} refused: {}", e.1),
        }
    } }
    println!("total folds {} inside {} scraps {} groups {}", sum[0], sum[1], sum[2], sum[3]);
}
