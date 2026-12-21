//! Simple patterns: holes drawn on a flat sheet, then pushed through the body.
//!
//! The sheet is the body's wall (or its face) laid flat. Its outline and holes go into a
//! constrained triangulation, so circles and corners are exact, and the sheet is then raised to
//! two faces joined along every free edge. A sheet that goes round the body has the same points
//! down its two seams, which become one, so the result is always closed.
use crate::mesher::{Mesh, Solid, V3};
use crate::pattern::Pattern;
use crate::web::{self, Wall};
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

pub type P2 = [f64; 2];

#[derive(Clone, Debug)]
pub struct Params {
    pub solid: Solid,
    /// A solid floor beyond the bottom and the top, as in the mesher's parameters.
    pub floor: [Option<Floor>; 2],
    pub pattern: Pattern,
    /// Across a hole: its diameter, or between its flat sides.
    pub hole: f64,
    /// The least material between two holes.
    pub gap: f64,
    /// Plain edge at the bottom, the top, and round a plate's or a cylinder's end.
    pub bottom: f64,
    pub top: f64,
    pub border: f64,
    /// Which of the Voronoi layouts.
    pub seed: u64,
}

/// A solid end of a hollow body: its thickness, and a round one's radius at its far side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Floor { pub thick: f64, pub radius: f64 }

/// One hole's outline about its centre, anticlockwise. `step`: longest piece of a straight side.
fn outline(pattern: Pattern, hole: f64, step: f64) -> Vec<P2> {
    let r = hole / 2.0;
    let corners: Vec<P2> = match pattern {
        Pattern::Round => {
            let n = ((PI / (1.0 - (0.01 / r).min(0.5)).acos()).ceil() as usize).clamp(32, 96);
            return (0..n).map(|i| { let (s, c) = (TAU * (i as f64 + 0.5) / n as f64).sin_cos(); [r * c, r * s] }).collect();
        }
        Pattern::Square => vec![[r, -r], [r, r], [-r, r], [-r, -r]],
        _ => (0..6).map(|i| { let (s, c) = (PI / 3.0 * i as f64 - PI / 6.0).sin_cos(); let k = r / (PI / 6.0).cos(); [k * c, k * s] }).collect(),
    };
    let n = corners.len();
    (0..n).flat_map(|i| {
        let (a, b) = (corners[i], corners[(i + 1) % n]);
        let m = ((b[0] - a[0]).hypot(b[1] - a[1]) / step).ceil().max(1.0) as usize;
        (0..m).map(move |k| { let t = k as f64 / m as f64; [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t] })
    }).collect()
}
/// A hole's height along the sheet, for its size.
fn tall(pattern: Pattern, hole: f64) -> f64 { if pattern == Pattern::Honeycomb { hole / (PI / 6.0).cos() } else { hole } }

/// Least distance between rows when holes in a row are `pitch` apart.
fn row_pitch(pattern: Pattern, hole: f64, gap: f64, pitch: f64) -> f64 {
    let d = hole + gap;
    match pattern {
        Pattern::Square => d,
        Pattern::Honeycomb => ((d - pitch / 4.0) / (PI / 6.0).cos()).max(d / 2.0 + hole / 8.0),
        _ => (d * d - pitch * pitch / 4.0).max(0.0).sqrt().max(d / 2.0),
    }
}
fn staggered(pattern: Pattern) -> bool { pattern != Pattern::Square }

/// Row heights that fill `lo..hi` evenly with whole holes; none when not one fits.
fn rows(pattern: Pattern, hole: f64, gap: f64, pitch: f64, lo: f64, hi: f64) -> Vec<f64> {
    let free = hi - lo - tall(pattern, hole);
    if free < -1e-9 { return vec![] }
    let n = (free.max(0.0) / row_pitch(pattern, hole, gap, pitch) + 1e-9).floor() as usize;
    if n == 0 { return vec![(lo + hi) / 2.0] }
    (0..=n).map(|i| lo + tall(pattern, hole) / 2.0 + free * i as f64 / n as f64).collect()
}

/// A flat sheet: points, and triangles turned anticlockwise.
struct Flat { points: Vec<P2>, tris: Vec<[u32; 3]> }

fn inside(p: P2, poly: &[P2]) -> bool {
    let mut odd = false;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] { odd = !odd }
    }
    odd
}

/// Triangulates `edge` (anticlockwise) less the `holes`, through the loose points `extra`.
fn flat(edge: &[P2], holes: &[Vec<P2>], extra: &[P2]) -> Result<Flat, String> {
    let bad = || "This hole layout didn't work out. Try a slightly different Hole size.".to_string();
    let (mut points, mut owner) = (Vec::new(), Vec::new());
    let mut lines: Vec<[usize; 2]> = Vec::new();
    for (k, ring) in std::iter::once(edge).chain(holes.iter().map(|h| h.as_slice())).enumerate() {
        let start = points.len();
        for (i, p) in ring.iter().enumerate() {
            points.push(*p);
            owner.push(k as u32);
            lines.push([start + i, start + (i + 1) % ring.len()]);
        }
    }
    for p in extra { points.push(*p); owner.push(u32::MAX) }
    let vertices: Vec<Point2<f64>> = points.iter().map(|p| Point2::new(p[0], p[1])).collect();
    let cdt = ConstrainedDelaunayTriangulation::<Point2<f64>>::try_bulk_load_cdt(vertices, lines, |_| ());
    let cdt = cdt.map_err(|_| bad())?;
    if cdt.num_vertices() != points.len() { return Err(bad()) }
    // The sheet is on the left of its edge and on the right of every hole's: start there, and
    // spread to every triangle that can be reached without crossing an outline.
    let ring = |a: usize, b: usize| { let k = owner[a]; let n = if k == 0 { edge.len() } else { holes[k as usize - 1].len() }; if b == a + 1 || a + 1 == b + n { (k == 0) as u8 } else { (k != 0) as u8 } };
    let mut kept = vec![false; cdt.num_all_faces()];
    let mut next = Vec::new();
    for e in cdt.directed_edges().filter(|e| e.is_constraint_edge()) {
        if ring(e.from().fix().index(), e.to().fix().index()) == 1 { next.extend(e.face().as_inner()) }
    }
    while let Some(f) = next.pop() {
        if std::mem::replace(&mut kept[f.fix().index()], true) { continue }
        for e in f.adjacent_edges() { if !e.is_constraint_edge() { next.extend(e.rev().face().as_inner()) } }
    }
    let tris = cdt.inner_faces().filter(|f| kept[f.fix().index()]).map(|f| f.vertices().map(|v| v.fix().index() as u32)).collect();
    // The triangulation may number its points its own way.
    let placed = cdt.vertices().map(|v| { let p = v.position(); [p.x, p.y] }).collect::<Vec<P2>>();
    if placed != points { return Err(bad()) }
    Ok(Flat { points, tris })
}

/// Points that keep triangles small on a curved wall, clear of every hole and edge.
fn filler(edge: &[P2], holes: &[(P2, f64)], step: f64) -> Vec<P2> {
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in edge { for k in 0..2 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]) } }
    let reach = holes.iter().map(|h| h.1).fold(0.0, f64::max) + 0.6 * step;
    let cell = |p: P2| ((p[0] / reach).floor() as i64, (p[1] / reach).floor() as i64);
    let mut near: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, h) in holes.iter().enumerate() { near.entry(cell(h.0)).or_default().push(i) }
    let mut border: HashMap<(i64, i64), Vec<P2>> = HashMap::new();
    let small = |p: P2| ((p[0] / step).floor() as i64, (p[1] / step).floor() as i64);
    for p in edge { border.entry(small(*p)).or_default().push(*p) }
    let mut out = Vec::new();
    let n = [0, 1].map(|k| ((hi[k] - lo[k]) / step).ceil().max(1.0) as usize);
    for j in 1..n[1] { for i in 0..=n[0] {
        let p = [lo[0] + (hi[0] - lo[0]) * (i as f64 + if j % 2 == 0 { 0.25 } else { 0.75 }) / (n[0] + 1) as f64, lo[1] + (hi[1] - lo[1]) * j as f64 / n[1] as f64];
        let around = |c: (i64, i64)| (-1..=1).flat_map(move |a| (-1..=1).map(move |b| (c.0 + a, c.1 + b)));
        if around(cell(p)).any(|c| near.get(&c).is_some_and(|v| v.iter().any(|h| (p[0] - holes[*h].0[0]).hypot(p[1] - holes[*h].0[1]) < holes[*h].1 + 0.5 * step))) { continue }
        if around(small(p)).any(|c| border.get(&c).is_some_and(|v| v.iter().any(|q| (p[0] - q[0]).hypot(p[1] - q[1]) < 0.5 * step))) { continue }
        if inside(p, edge) { out.push(p) }
    } }
    out
}

/// The mesh being put together.
#[derive(Default)]
struct Build { points: Vec<V3>, tris: Vec<[u32; 3]> }
impl Build {
    fn add(&mut self, p: V3) -> u32 { self.points.push(p); self.points.len() as u32 - 1 }
    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) { self.tris.push([a, b, c]); self.tris.push([a, c, d]) }
    /// Raises a flat sheet: `out` places each point on the face that sees the sheet anticlockwise,
    /// `back` on the other. `same` joins a point to another (the two seams). Free edges are walled,
    /// except those `open` names (by point numbers). Returns each point's two vertices.
    fn raise(&mut self, f: &Flat, same: &HashMap<u32, u32>, out: impl Fn(u32) -> u32, back: impl Fn(u32) -> u32, open: impl Fn(u32, u32) -> bool) {
        let id = |i: u32| *same.get(&i).unwrap_or(&i);
        let mut edges: HashMap<(u32, u32), ()> = HashMap::with_capacity(f.tris.len() * 3);
        for t in &f.tris {
            let t = t.map(id);
            for i in 0..3 { edges.insert((t[i], t[(i + 1) % 3]), ()); }
            self.tris.push(t.map(&out));
            self.tris.push([back(t[0]), back(t[2]), back(t[1])]);
        }
        let mut free: Vec<(u32, u32)> = edges.keys().filter(|(a, b)| !edges.contains_key(&(*b, *a))).copied().collect();
        free.sort_unstable();
        for (a, b) in free { if !open(a, b) { self.quad(out(b), out(a), back(a), back(b)) } }
    }
    fn done(self) -> Mesh { Mesh { points: self.points, tris: self.tris, crumbs: 0, lost: 0.0, pieces: 1, stray: 0.0, skin: Vec::new() } }
}

/// Longest edge that stays within 0.03 mm of a circle.
fn chord(r: f64) -> f64 { (8.0 * r * 0.03).sqrt().clamp(0.4, 6.0) }

/// Most holes in one body: past this the file and the wait get silly.
pub const MOST: usize = 12_000;
/// How many holes these settings ask for, roughly.
pub fn count(p: &Params) -> f64 {
    let d = p.hole + p.gap;
    let area = match p.solid {
        Solid::Block { x, y, height } => { let mut s = [x, y, height]; s.sort_by(f64::total_cmp); s[1] * s[2] }
        Solid::Rod { r, .. } => PI * r * r,
        Solid::Cone { r, .. } => PI * r[0].min(r[1]).powi(2),
        Solid::Pipe { r_out, height, .. } => TAU * r_out * height,
        Solid::Cup { outer, height, .. } => PI * (outer[0] + outer[1]) * height,
        Solid::Tube { x, y, height, .. } => 2.0 * (x + y) * height,
    };
    area / (d * d * if staggered(p.pattern) { 0.866 } else { 1.0 })
}

/// Holes centred in a rectangle `a` × `b` with a plain edge: whole ones only, spread evenly.
fn grid(p: &Params, a: [f64; 2], b: [f64; 2]) -> Vec<P2> {
    let wide = a[1] - a[0] - p.hole;
    if wide < -1e-9 { return vec![] }
    let d = p.hole + p.gap;
    let n = (wide.max(0.0) / d + 1e-9).floor() as usize;
    let pitch = if n > 0 { wide / n as f64 } else { d };
    let levels = rows(p.pattern, p.hole, p.gap, pitch, b[0], b[1]);
    let mid = (a[0] + a[1]) / 2.0;
    levels.iter().enumerate().flat_map(|(j, v)| {
        let m = if staggered(p.pattern) && j % 2 == 1 { n } else { n + 1 };
        (0..m).map(move |i| [mid + (i as f64 - (m as f64 - 1.0) / 2.0) * pitch, *v])
    }).collect()
}

pub fn build(p: &Params) -> Result<Mesh, String> {
    match p.solid {
        Solid::Block { .. } => plate(p),
        Solid::Rod { .. } | Solid::Cone { .. } => disc(p),
        Solid::Pipe { r_in, r_out, height } => around(p, [r_in; 2], [r_out; 2], height),
        Solid::Cup { inner, outer, height } => around(p, inner, outer, height),
        Solid::Tube { x, y, inner, height } => tube(p, x, y, inner, height),
    }
}

const NONE: &str = "No holes fit. Use a smaller Hole size, or a thinner plain edge or solid ends.";

fn at(c: P2, shape: &[P2]) -> Vec<P2> { shape.iter().map(|q| [c[0] + q[0], c[1] + q[1]]).collect() }

/// A block: holes through its thinnest way.
fn plate(p: &Params) -> Result<Mesh, String> {
    let Solid::Block { x, y, height } = p.solid else { unreachable!() };
    let size = [x, y, height];
    let w = if height <= x.min(y) + 1e-9 { 2 } else if x < y { 0 } else { 1 };
    // u and v in the sheet, with u × v along w.
    let (u, v) = ((w + 1) % 3, (w + 2) % 3);
    // Rows run along the longer side.
    let swap = size[v] > size[u];
    let (a, b) = if swap { (size[v], size[u]) } else { (size[u], size[v]) };
    let e = p.border;
    let centres = grid(p, [e, a - e], [e, b - e]);
    if centres.is_empty() { return Err(NONE.into()) }
    let shape = outline(p.pattern, p.hole, f64::MAX);
    let holes: Vec<Vec<P2>> = centres.iter().map(|c| at(*c, &shape)).collect();
    let f = flat(&[[0.0, 0.0], [a, 0.0], [a, b], [0.0, b]], &holes, &[])?;
    let mut m = Build::default();
    let low = [-x / 2.0, -y / 2.0, 0.0];
    let n = f.points.len() as u32;
    for far in [true, false] { for q in &f.points {
        let mut s = low;
        // Turning the sheet a quarter keeps it the right way round.
        let (pu, pv) = if swap { (size[u] - q[1], q[0]) } else { (q[0], q[1]) };
        s[u] += pu;
        s[v] += pv;
        if far { s[w] += size[w] }
        m.add(s);
    } }
    m.raise(&f, &HashMap::new(), |i| i, |i| i + n, |_, _| false);
    Ok(m.done())
}

/// A solid cylinder or cone: holes from end to end.
fn disc(p: &Params) -> Result<Mesh, String> {
    let (r, height) = match p.solid { Solid::Rod { r, height } => ([r; 2], height), Solid::Cone { r, height } => (r, height), _ => unreachable!() };
    let least = r[0].min(r[1]);
    let free = least - p.border;
    let d = p.hole + p.gap;
    let shape = outline(p.pattern, p.hole, f64::MAX);
    let up = row_pitch(p.pattern, p.hole, p.gap, d);
    let k = (least / up).ceil() as i64 + 1;
    let k2 = (least / d).ceil() as i64 + 1;
    // Centred on a hole or between holes, whichever holds more.
    let lay = |from: P2| -> Vec<P2> {
        (-k..=k).flat_map(|j| (-k2..=k2).map(move |i| (i, j))).map(|(i, j)| {
            let odd = if staggered(p.pattern) && j.rem_euclid(2) == 1 { 0.5 } else { 0.0 };
            [(i as f64 + odd) * d + from[0], j as f64 * up + from[1]]
        }).filter(|c| shape.iter().all(|q| (c[0] + q[0]).hypot(c[1] + q[1]) <= free + 1e-9)).collect()
    };
    let centres = [[0.0, 0.0], [d / 2.0, if staggered(p.pattern) { up / 3.0 } else { d / 2.0 }], [d / 2.0, 0.0]].map(lay).into_iter().max_by_key(|c| c.len()).unwrap();
    if centres.is_empty() { return Err(NONE.into()) }
    let holes: Vec<Vec<P2>> = centres.iter().map(|c| at(*c, &shape)).collect();
    let big = r[0].max(r[1]);
    let ring = ((TAU * big / chord(big)).ceil() as usize).max(48);
    let edge: Vec<P2> = (0..ring).map(|i| { let (s, c) = (TAU * i as f64 / ring as f64).sin_cos(); [least * c, least * s] }).collect();
    let f = flat(&edge, &holes, &[])?;
    let mut m = Build::default();
    let n = f.points.len() as u32;
    for (z, r) in [(height, r[1]), (0.0, r[0])] { for (i, q) in f.points.iter().enumerate() {
        let k = if i < ring { r / least } else { 1.0 };
        m.add([q[0] * k, q[1] * k, z]);
    } }
    m.raise(&f, &HashMap::new(), |i| i, |i| i + n, |_, _| false);
    Ok(m.done())
}

/// A pipe, straight or tapered, with or without solid ends beyond it: holes through the wall.
fn around(p: &Params, inner: [f64; 2], outer: [f64; 2], height: f64) -> Result<Mesh, String> {
    let line = |r: [f64; 2], z: f64| r[0] + (r[1] - r[0]) * z / height;
    // Holes run straight in toward the middle, so what is between them is thinnest on the inside:
    // spaced for the gap there. Sizes are true on the outside.
    let squeeze = (0..2).map(|k| outer[k] / inner[k]).fold(1.0, f64::max);
    let gap = p.gap * squeeze;
    let d = p.hole + gap;
    // Plain holes: as many in every row, set by the narrow end.
    let wide = outer[0].max(outer[1]);
    let slant = (outer[1] - outer[0]).hypot(height) / height;
    let edge = |x: f64| x.max(p.gap);
    let (lo, hi) = (edge(p.bottom), height - edge(p.top));
    let least = line(outer, lo.max(0.0)).min(line(outer, hi.min(height)));
    let step = chord(wide);
    // The sheet's width is the angle times the widest radius.
    let full = TAU * wide;
    let (mut holes, mut spots, mut seam): (Vec<Vec<P2>>, Vec<(P2, f64)>, Vec<P2>) = (Vec::new(), Vec::new(), Vec::new());
    let lines;
    if p.pattern == Pattern::Voronoi {
        if TAU * least < 3.0 * d { return Err("Holes too big to go round this shape. Use a smaller Hole size.".into()) }
        if hi - lo < 0.5 * p.hole { return Err(NONE.into()) }
        let wall = Wall::Round { r: outer[0], grow: (outer[1] - outer[0]) / (outer[1] - outer[0]).hypot(height), s: [lo * slant, hi * slant] };
        let w = web::cover(&wall, p.hole, gap, p.seed, step);
        if w.holes.is_empty() || w.seam.is_empty() { return Err(NONE.into()) }
        let flat = |q: &P2| [q[0] * wide, q[1] / slant];
        for (c, ring) in &w.holes {
            let (c, ring): (P2, Vec<P2>) = (flat(c), ring.iter().map(flat).collect());
            spots.push((c, ring.iter().map(|q| (q[0] - c[0]).hypot(q[1] - c[1])).fold(0.0, f64::max)));
            holes.push(ring);
        }
        seam.push([w.seam[0][0] * wide, 0.0]);
        seam.extend(w.seam.iter().map(flat).filter(|q| q[1] > 1e-3 * height && q[1] < height * 0.999));
        seam.push([seam[seam.len() - 1][0], height]);
        lines = 1;
    } else {
        let n = (TAU * least / d + 1e-9).floor() as usize;
        if n < 3 { return Err("Holes too big to go round this shape. Use a smaller Hole size.".into()) }
        let turn = TAU / n as f64;
        let levels: Vec<f64> = rows(p.pattern, p.hole, gap, d, lo * slant, hi * slant).iter().map(|s| s / slant).collect();
        if levels.is_empty() { return Err(NONE.into()) }
        let shape = outline(p.pattern, p.hole, step);
        let offset = |j: usize| if staggered(p.pattern) && j % 2 == 1 { turn / 2.0 * wide } else { 0.0 };
        for (j, z) in levels.iter().enumerate() { for i in 0..n {
            let u = offset(j) + (i as f64 + 0.5) * turn * wide;
            let ring: Vec<P2> = shape.iter().map(|q| { let z = z + q[1] / slant; [u + q[0] * wide / line(outer, z), z] }).collect();
            let reach = ring.iter().map(|q| (q[0] - u).hypot(q[1] - z)).fold(0.0, f64::max);
            spots.push(([u, *z], reach));
            holes.push(ring);
        } }
        // The seam goes up midway between holes, stepping across between rows.
        seam.push([offset(0), 0.0]);
        for (j, z) in levels.iter().enumerate() {
            let room = tall(p.pattern, p.hole) / slant * if p.pattern == Pattern::Honeycomb { 0.25 } else { 0.22 };
            for q in [[offset(j), z - room], [offset(j), z + room]] { if q[1] > seam[seam.len() - 1][1] + 1e-6 { seam.push(q) } }
        }
        seam.push([offset(levels.len() - 1), height]);
        lines = n * 4;
    }
    let seam: Vec<P2> = {
        let mut s = Vec::new();
        for w in seam.windows(2) {
            let m = ((w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) / step).ceil().max(1.0) as usize;
            for k in 0..m { let t = k as f64 / m as f64; s.push([w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t]) }
        }
        s.push(seam[seam.len() - 1]);
        s
    };
    let m = ((full / step).ceil() as usize).max(lines);
    let across = |k: usize| full * k as f64 / m as f64;
    // Anticlockwise: bottom, right seam, top, left seam.
    let mut edge: Vec<P2> = (0..m).map(|k| [seam[0][0] + across(k), 0.0]).collect();
    let right = edge.len() as u32;
    edge.extend(seam.iter().map(|q| [q[0] + full, q[1]]));
    let (last, end) = (seam.len() as u32 - 1, seam[seam.len() - 1]);
    edge.extend((1..m).rev().map(|k| [end[0] + across(k), height]));
    let left = edge.len() as u32;
    edge.extend(seam[1..].iter().rev().copied());
    let rim = edge.len() as u32;
    // Each right seam point is its left one: the bottom corner is point 0, the rest run downward.
    let same: HashMap<u32, u32> = (0..=last).map(|k| (right + k, if k == 0 { 0 } else { left + last - k })).collect();
    let f = flat(&edge, &holes, &filler(&edge, &spots, step))?;
    let count = f.points.len() as u32;
    let mut b = Build::default();
    for r in [outer, inner] { for q in &f.points {
        let (s, c) = (q[0] / wide).sin_cos();
        let r = line(r, q[1]);
        b.add([r * c, r * s, q[1]]);
    } }
    let ends = [p.floor[0].is_some(), p.floor[1].is_some()];
    let on = |i: u32, z: f64| i < rim && f.points[i as usize][1] == z;
    // Seen from outside, angle to the right and height up is anticlockwise.
    b.raise(&f, &same, |i| i, |i| i + count, |x, y| (ends[0] && on(x, 0.0) && on(y, 0.0)) || (ends[1] && on(x, height) && on(y, height)));
    let bottom: Vec<u32> = (0..right).collect();
    let top: Vec<u32> = std::iter::once(left).chain((right + last + 1..left).rev()).collect();
    for (k, ring) in [bottom, top].into_iter().enumerate() {
        let Some(floor) = p.floor[k] else { continue };
        let z = if k == 0 { -floor.thick } else { height + floor.thick };
        let outside: Vec<(u32, V3)> = ring.iter().map(|i| { let q = b.points[*i as usize]; let g = floor.radius / q[0].hypot(q[1]); (*i, [q[0] * g, q[1] * g, z]) }).collect();
        let within: Vec<u32> = ring.iter().map(|i| i + count).collect();
        lid(&mut b, &outside, &within, if k == 0 { 0.0 } else { height }, z, k == 1);
    }
    Ok(b.done())
}

/// Closes a hollow body's end with solid material from its wall's end at `near` to `far`.
/// `outside`: the wall's outer vertices there and where each one's far corner goes; `within`: the
/// inner ones. Both run anticlockwise seen from above.
fn lid(b: &mut Build, outside: &[(u32, V3)], within: &[u32], near: f64, far: f64, top: bool) {
    let n = outside.len();
    let low: Vec<u32> = outside.iter().map(|o| b.add(o.1)).collect();
    let mid = |b: &Build, v: &[u32]| { let mut m = [0.0; 2]; for i in v { for k in 0..2 { m[k] += b.points[*i as usize][k] / v.len() as f64 } } m };
    let (c0, c1) = (mid(b, &low), mid(b, within));
    let (far_c, near_c) = (b.add([c0[0], c0[1], far]), b.add([c1[0], c1[1], near]));
    let push = |b: &mut Build, t: [u32; 3]| b.tris.push(if top { [t[0], t[2], t[1]] } else { t });
    for i in 0..n {
        let j = (i + 1) % n;
        // Side, seen from outside; far face, seen from beyond it; near face, seen from the hollow.
        push(b, [low[i], low[j], outside[j].0]);
        push(b, [low[i], outside[j].0, outside[i].0]);
        push(b, [far_c, low[j], low[i]]);
    }
    for i in 0..within.len() { push(b, [near_c, within[i], within[(i + 1) % within.len()]]) }
}

/// A hollow box: each wall is its own sheet between solid corners.
fn tube(p: &Params, x: f64, y: f64, inner: [f64; 4], height: f64) -> Result<Mesh, String> {
    let [x0, x1, y0, y1] = inner;
    let edge = |e: f64| e.max(p.gap);
    let (lo, hi) = (edge(p.bottom), height - edge(p.top));
    let mut b = Build::default();
    // Corners anticlockwise from (-x, -y): inner, and outer.
    let ins: [P2; 4] = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    let outs: [P2; 4] = [[-x / 2.0, -y / 2.0], [x / 2.0, -y / 2.0], [x / 2.0, y / 2.0], [-x / 2.0, y / 2.0]];
    let both = |b: &mut Build, q: P2| [b.add([q[0], q[1], 0.0]), b.add([q[0], q[1], height])];
    let inside: Vec<[u32; 2]> = ins.iter().map(|q| both(&mut b, *q)).collect();
    let corner: Vec<[u32; 2]> = outs.iter().map(|q| both(&mut b, *q)).collect();
    let shape = outline(p.pattern, p.hole, f64::MAX);
    let mut any = false;
    let (mut outside, mut seen) = (Vec::new(), Vec::new());
    for k in 0..4 {
        let (a, c) = (ins[k], ins[(k + 1) % 4]);
        let long = (c[0] - a[0]).hypot(c[1] - a[1]);
        let along = [(c[0] - a[0]) / long, (c[1] - a[1]) / long];
        // The outer wall square to it: walls 0 and 2 lie along X.
        let over = |q: P2| if k % 2 == 0 { [q[0], outs[k][1]] } else { [outs[k][0], q[1]] };
        let holes: Vec<Vec<P2>> = if p.pattern == Pattern::Voronoi {
            if (long - 2.0 * p.gap).min(hi - lo) < 0.5 * p.hole { vec![] } else {
                web::cover(&Wall::Flat { t: [p.gap, long - p.gap], s: [lo, hi] }, p.hole, p.gap, p.seed * 4 + k as u64, f64::MAX).holes.into_iter().map(|h| h.1).collect()
            }
        } else { grid(p, [p.gap, long - p.gap], [lo, hi]).iter().map(|c| at(*c, &shape)).collect() };
        any |= !holes.is_empty();
        let f = flat(&[[0.0, 0.0], [long, 0.0], [long, height], [0.0, height]], &holes, &[])?;
        let (s, e) = (both(&mut b, over(a)), both(&mut b, over(c)));
        let mut pair = vec![[s[0], inside[k][0]], [e[0], inside[(k + 1) % 4][0]], [e[1], inside[(k + 1) % 4][1]], [s[1], inside[k][1]]];
        for q in &f.points[4..] {
            let w = [a[0] + along[0] * q[0], a[1] + along[1] * q[0]];
            let o = over(w);
            pair.push([b.add([o[0], o[1], q[1]]), b.add([w[0], w[1], q[1]])]);
        }
        let (floor, roof) = (p.floor[0].is_some(), p.floor[1].is_some());
        b.raise(&f, &HashMap::new(), |i| pair[i as usize][0], |i| pair[i as usize][1], |i, j| match (i.min(j), i.max(j)) {
            (0, 1) => floor,
            (2, 3) => roof,
            (1, 2) | (0, 3) => true,
            _ => false,
        });
        outside.push((s, e));
        seen.push(k);
    }
    if !any { return Err(NONE.into()) }
    for k in 0..4 {
        // The post at corner k: between wall k-1's end and wall k's start.
        let (before, after) = (outside[(k + 3) % 4].1, outside[k].0);
        b.quad(before[0], corner[k][0], corner[k][1], before[1]);
        b.quad(corner[k][0], after[0], after[1], corner[k][1]);
        if p.floor[0].is_none() { b.quad(inside[k][0], after[0], corner[k][0], before[0]) }
        if p.floor[1].is_none() { b.quad(inside[k][1], before[1], corner[k][1], after[1]) }
    }
    for t in 0..2 {
        let Some(floor) = p.floor[t] else { continue };
        let far = if t == 0 { -floor.thick } else { height + floor.thick };
        let ring: Vec<u32> = (0..4).flat_map(|k| [corner[k][t], outside[k].0[t], outside[k].1[t]]).collect();
        let ring: Vec<(u32, V3)> = ring.into_iter().map(|i| { let q = b.points[i as usize]; (i, [q[0], q[1], far]) }).collect();
        let within: Vec<u32> = inside.iter().map(|i| i[t]).collect();
        lid(&mut b, &ring, &within, if t == 0 { 0.0 } else { height }, far, t == 1);
    }
    Ok(b.done())
}
