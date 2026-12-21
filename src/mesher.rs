//! Lattice mesher for blocks, and for straight or tapered pipes and solid rounds.
//!
//! The body is filled with a grid that fits it exactly, each grid cell cut into six tetrahedra.
//! The lattice sheet is the part of each tetrahedron between two level sets of a distance field
//! (-wall/2 and +wall/2). The grid's outer planes are the body's faces, so cut ends are capped
//! there, flat and crisp. Every vertex is named by the grid edge it sits on, so neighbouring
//! pieces share vertices and the surface closes without any welding distance.
//!
//! - Pipe: the pattern wraps round. One cell of the lap is meshed and stamped.
//! - Block: the pattern runs straight, a whole number of cells along each side.
//! - Rod: the pattern runs straight; the square grid is pressed into a disc.
//! - Tube (hollow box): as a block, less the cells in the hollow.
//! - Cup (tapered pipe): as a pipe, with cells that shrink evenly toward the narrow end, so the
//!   pattern keeps its proportions and still closes on itself round the lap.
//! - Cone (flat-ended): as a rod, the disc growing or shrinking on the way up.
use crate::pattern::Pattern;
use crate::sheet::Floor;
use crate::tidy;
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};
use std::hash::{BuildHasherDefault, Hasher};

/// The body, in its own axes: Z up from 0 to `height`, centred on X and Y.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Solid {
    Block { x: f64, y: f64, height: f64 },
    Pipe { r_in: f64, r_out: f64, height: f64 },
    Rod { r: f64, height: f64 },
    /// A tapered pipe: inner and outer radius at the bottom and at the top.
    Cup { inner: [f64; 2], outer: [f64; 2], height: f64 },
    /// A solid cone with flat ends: radius at the bottom and at the top.
    Cone { r: [f64; 2], height: f64 },
    /// A hollow box: its outside, and the hollow from x0 to x1 and y0 to y1.
    Tube { x: f64, y: f64, inner: [f64; 4], height: f64 },
}
impl Solid {
    pub fn height(&self) -> f64 {
        match *self { Solid::Block { height, .. } | Solid::Pipe { height, .. } | Solid::Rod { height, .. } | Solid::Cup { height, .. } | Solid::Cone { height, .. } | Solid::Tube { height, .. } => height }
    }
    pub fn volume(&self) -> f64 {
        let full = |r: [f64; 2], h: f64| PI * h / 3.0 * (r[0] * r[0] + r[0] * r[1] + r[1] * r[1]);
        match *self {
            Solid::Block { x, y, height } => x * y * height,
            Solid::Pipe { r_in, r_out, height } => PI * (r_out * r_out - r_in * r_in) * height,
            Solid::Rod { r, height } => PI * r * r * height,
            Solid::Cup { inner, outer, height } => full(outer, height) - full(inner, height),
            Solid::Cone { r, height } => full(r, height),
            Solid::Tube { x, y, inner: [x0, x1, y0, y1], height } => (x * y - (x1 - x0) * (y1 - y0)) * height,
        }
    }
    /// A tapered pipe's middle radius at the bottom and the top, and its length along the slope.
    fn middle(inner: [f64; 2], outer: [f64; 2], height: f64) -> ([f64; 2], f64) {
        let m = [(inner[0] + outer[0]) / 2.0, (inner[1] + outer[1]) / 2.0];
        (m, (m[1] - m[0]).hypot(height))
    }
    /// How small the smallest cell is, as a share of the cell size asked for.
    pub fn narrowing(&self) -> f64 {
        match *self { Solid::Cup { inner, outer, height } => { let (m, _) = Solid::middle(inner, outer, height); 2.0 * m[0].min(m[1]) / (m[0] + m[1]) } _ => 1.0 }
    }
    /// The volume that stands for this body's triangle count: tapered bodies have finer ends.
    pub fn load(&self) -> f64 {
        match *self {
            Solid::Cup { inner, outer, height } => { let (m, _) = Solid::middle(inner, outer, height); self.volume() * (m[0] + m[1]).powi(2) / (4.0 * m[0] * m[1]) }
            Solid::Cone { r, height } => PI * r[0].max(r[1]).powi(2) * height,
            _ => self.volume(),
        }
    }
    /// Area of the faces the pattern is cut by, its ends left out.
    pub fn skin(&self) -> f64 {
        let side = |r: [f64; 2], h: f64| PI * (r[0] + r[1]) * (r[1] - r[0]).hypot(h);
        match *self {
            Solid::Block { x, y, height } => 2.0 * (x + y) * height,
            Solid::Pipe { r_in, r_out, height } => TAU * (r_in + r_out) * height,
            Solid::Rod { r, height } => TAU * r * height,
            Solid::Cup { inner, outer, height } => side(inner, height) + side(outer, height),
            Solid::Cone { r, height } => side(r, height),
            Solid::Tube { x, y, inner: [x0, x1, y0, y1], height } => 2.0 * (x + y + x1 - x0 + y1 - y0) * height,
        }
    }
    /// The least thickness the pattern has to cross.
    pub fn across(&self) -> f64 {
        match *self {
            Solid::Block { x, y, height } => x.min(y).min(height),
            Solid::Pipe { r_in, r_out, .. } => r_out - r_in,
            Solid::Rod { r, height } => (2.0 * r).min(height),
            Solid::Cup { inner, outer, height } => { let (_, l) = Solid::middle(inner, outer, height); (outer[0] - inner[0]).min(outer[1] - inner[1]) * height / l }
            Solid::Cone { r, height } => (2.0 * r[0].min(r[1])).min(height),
            Solid::Tube { x, y, inner: [x0, x1, y0, y1], .. } => (x0 + x / 2.0).min(x / 2.0 - x1).min(y0 + y / 2.0).min(y / 2.0 - y1),
        }
    }
    /// The body with `t / 2` off every wall. Its ends are the mesher's to move.
    fn trimmed(&self, t: f64) -> Solid {
        let h = t / 2.0;
        match *self {
            Solid::Block { x, y, height } => Solid::Block { x: x - t, y: y - t, height },
            Solid::Pipe { r_in, r_out, height } => Solid::Pipe { r_in: r_in + h, r_out: r_out - h, height },
            Solid::Rod { r, height } => Solid::Rod { r: r - h, height },
            Solid::Cup { inner, outer, height } => {
                let (_, l) = Solid::middle(inner, outer, height);
                let h = h * l / height;
                Solid::Cup { inner: inner.map(|r| r + h), outer: outer.map(|r| r - h), height }
            }
            Solid::Cone { r, height } => Solid::Cone { r: r.map(|r| r - h), height },
            Solid::Tube { x, y, inner: [x0, x1, y0, y1], height } => Solid::Tube { x: x - t, y: y - t, inner: [x0 - h, x1 + h, y0 - h, y1 + h], height },
        }
    }
    /// Whether a grid point (angle, radius, z, or x, y, z) is in the body between two heights.
    fn holds(&self, g: V3, polar: bool, z0: f64, z1: f64) -> bool {
        const E: f64 = 1e-9;
        if g[2] < z0 - E || g[2] > z1 + E { return false }
        let (r, _) = self.radii(g[2]);
        match *self {
            Solid::Block { x, y, .. } => g[0].abs() <= x / 2.0 + E && g[1].abs() <= y / 2.0 + E,
            Solid::Tube { x, y, inner: [x0, x1, y0, y1], .. } => g[0].abs() <= x / 2.0 + E && g[1].abs() <= y / 2.0 + E && !(g[0] > x0 + E && g[0] < x1 - E && g[1] > y0 + E && g[1] < y1 - E),
            _ if polar => g[1] >= r[0] - E && g[1] <= r[1] + E,
            _ => g[0].hypot(g[1]) <= r[1] + E,
        }
    }
    /// The outer and inner radius at a height, and the change of each per mm up.
    fn radii(&self, z: f64) -> ([f64; 2], [f64; 2]) {
        let line = |r: [f64; 2], h: f64| (r[0] + (r[1] - r[0]) * z / h, (r[1] - r[0]) / h);
        match *self {
            Solid::Block { .. } | Solid::Tube { .. } => ([0.0; 2], [0.0; 2]),
            Solid::Pipe { r_in, r_out, .. } => ([r_in, r_out], [0.0; 2]),
            Solid::Rod { r, .. } => ([0.0, r], [0.0; 2]),
            Solid::Cup { inner, outer, height } => { let (a, b) = (line(inner, height), line(outer, height)); ([a.0, b.0], [a.1, b.1]) }
            Solid::Cone { r, height } => { let b = line(r, height); ([0.0, b.0], [0.0, b.1]) }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Params {
    pub solid: Solid,
    pub pattern: Pattern,
    pub cell: f64,
    pub wall: f64,
    /// Thickness of the solid bottom and top in mm; 0 for open lattice.
    pub bottom: f64,
    pub top: f64,
    /// Grid spacing in mm.
    pub detail: f64,
    /// Where the body cuts the pattern: extra phase along each axis (radians; 2π is one cell).
    pub shift: V3,
    /// Solid floors beyond the bottom and the top of a hollow body; that end's thickness above is then 0.
    pub floor: [Option<Floor>; 2],
    /// Smooth the pattern's surface; not needed just to see whether it holds together.
    pub tidy: bool,
    /// How far the finished surface may stray from the true one, in mm; 0 leaves the grid's triangles.
    pub stray: f64,
    /// Most triangles refining may reach.
    pub most: usize,
    /// The thinnest wall that can be printed, in mm: the strands are joined by at least this much.
    pub least: f64,
    /// Takes half of this off every face, in mm. What is left is where a strand this thick fits, so
    /// joins thinner than it are gone; only for testing a cut.
    pub trim: f64,
}

pub struct Mesh {
    pub points: Vec<V3>,
    pub tris: Vec<[u32; 3]>,
    /// Loose crumbs removed, and their share of the lattice's volume.
    pub crumbs: usize,
    pub lost: f64,
    /// Connected pieces left (1 for a printable part).
    pub pieces: usize,
    /// How far the surface still strays, in mm, where `most` triangles weren't enough; else 0.
    pub stray: f64,
    /// Which triangles are the pattern's own surface, not a cut face or a solid end.
    pub skin: Vec<bool>,
}

pub type V3 = [f64; 3];
pub fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
pub fn dot(a: V3, b: V3) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn steps(p: Ix) -> V3 { p.map(|c| c as f64) }
fn mean(p: &[V3]) -> V3 { let mut m = [0.0; 3]; for q in p { for k in 0..3 { m[k] += q[k] / p.len() as f64 } } m }

#[derive(Default)]
struct Fast(u64);
impl Hasher for Fast {
    fn finish(&self) -> u64 { self.0 ^ (self.0 >> 29) }
    fn write(&mut self, b: &[u8]) { for x in b { self.write_u64(*x as u64) } }
    fn write_u32(&mut self, x: u32) { self.write_u64(x as u64) }
    fn write_u64(&mut self, x: u64) { self.0 = (self.0.rotate_left(23) ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15) }
    fn write_u8(&mut self, x: u8) { self.write_u64(x as u64) }
    fn write_isize(&mut self, x: isize) { self.write_u64(x as u64) }
}
type Map<K, V> = HashMap<K, V, BuildHasherDefault<Fast>>;

/// The pattern's distance field, in mm, over grid coordinates: (angle, radius, z) for a pipe,
/// (x, y, z) otherwise.
struct Field { pattern: Pattern, polar: bool, k: V3, phase: V3, slope: Option<Slope> }
/// A tapered pipe's own directions: along its middle line and square to it.
struct Slope { r0: f64, sin: f64, cos: f64, least: f64, fit: f64 }
impl Field {
    /// Distance and its gradient along the three directions, per mm.
    fn eval(&self, q: V3) -> (f64, V3) {
        if let Some(s) = &self.slope { return self.tapered(s, q) }
        let at = |i: usize| self.k[i] * q[i] + self.phase[i];
        let (g, mut d) = self.pattern.eval(at(0), at(1), at(2));
        d = [d[0] * self.k[0] / if self.polar { q[1] } else { 1.0 }, d[1] * self.k[1], d[2] * self.k[2]];
        // The small constant keeps the field finite at the middle of a pore, far from the sheet.
        let len = (dot(d, d) + (0.15 * self.pattern.slope() * self.k[2]).powi(2)).sqrt();
        (g / len, [d[0] / len, d[1] / len, d[2] / len])
    }
    /// The same on a cone: every direction's wavelength goes with the distance from the axis.
    fn tapered(&self, s: &Slope, q: V3) -> (f64, V3) {
        let n = self.k[0];
        let along = (q[1] - s.r0) * s.sin + q[2] * s.cos;
        let off = (q[1] - s.r0) * s.cos - q[2] * s.sin;
        let free = s.r0 + along * s.sin;
        let (rho, grows) = if free > s.least { (free, s.sin) } else { (s.least, 0.0) };
        // The integral of 1 / rho along the slope.
        let turns = if s.sin.abs() < 1e-9 { along / s.r0 } else if grows != 0.0 { (rho / s.r0).ln() / s.sin } else { (rho / s.r0).ln() / s.sin + (free - rho) / s.sin / rho };
        let (g, d) = self.pattern.eval(n * q[0] + self.phase[0], n * off / rho + self.phase[1], s.fit * n * turns + self.phase[2]);
        let k = n / rho;
        let (across, up) = (d[1] * k, d[2] * s.fit * k - d[1] * k * off / rho * grows);
        let d = [d[0] * n / q[1], across * s.cos + up * s.sin, up * s.cos - across * s.sin];
        let len = (dot(d, d) + (0.15 * self.pattern.slope() * k).powi(2)).sqrt();
        (g / len, d.map(|c| c / len))
    }
}

/// A named vertex: a grid point, a crossing on a grid edge, or a point of a solid end's outer face.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key { Grid(u32), Cross(u32, u32, bool), Plate(u32, bool), Middle(bool, bool) }
type Ix = [usize; 3];
/// A vertex, and 1 when it belongs to the next slice round.
type Vx = (u32, u8);

struct Grid<'a> {
    f: &'a Field,
    half: f64,
    n: Ix,
    /// Angle of one slice, for a pipe (the first axis closes on itself); 0 otherwise.
    turn: f64,
    q: Vec<V3>,
    /// The two end layers as they were before any point was nudged: bottom, top, for each column.
    rest: Vec<[V3; 2]>,
    d: Vec<f64>,
    ids: Map<Key, u32>,
    verts: Vec<V3>,
    tris: Vec<[Vx; 3]>,
    /// Which of `tris` are the pattern's own surface, not a cut face or a solid end.
    skin: Vec<bool>,
    sheet: bool,
}

impl Grid<'_> {
    fn round(&self) -> bool { self.turn > 0.0 }
    fn at(&self, p: Ix) -> usize {
        let i = if self.round() { p[0] % self.n[0] } else { p[0] };
        (i * (self.n[1] + 1) + p[1]) * (self.n[2] + 1) + p[2]
    }
    fn over(&self, p: Ix) -> u8 { (self.round() && p[0] >= self.n[0]) as u8 }
    fn dist(&self, p: Ix) -> f64 { self.d[self.at(p)] }
    fn pos(&self, p: Ix) -> V3 {
        let mut q = self.q[self.at(p)];
        if self.over(p) == 1 { q[0] += self.turn }
        q
    }
    fn world(&self, q: V3) -> V3 { if self.round() { [q[1] * q[0].cos(), q[1] * q[0].sin(), q[2]] } else { q } }
    fn put(&mut self, key: Key, q: V3) -> u32 {
        let next = self.verts.len() as u32;
        *self.ids.entry(key).or_insert_with(|| { self.verts.push(q); next })
    }
    fn grid(&mut self, p: Ix) -> Vx {
        let a = self.at(p);
        (self.put(Key::Grid(a as u32), self.q[a]), self.over(p))
    }
    /// Where the edge between two grid points crosses the level (`up`: +wall/2).
    fn cross(&mut self, a: Ix, b: Ix, up: bool) -> Vx {
        let (mut a, mut b) = if a < b { (a, b) } else { (b, a) };
        let wrap = self.over(a);
        if wrap == 1 { a[0] -= self.n[0]; b[0] -= self.n[0] }
        let key = Key::Cross(self.at(a) as u32, self.at(b) as u32, up);
        if let Some(&v) = self.ids.get(&key) { return (v, wrap) }
        let level = if up { self.half } else { -self.half };
        let (pa, pb) = (self.pos(a), self.pos(b));
        let mix = |t: f64| [pa[0] + (pb[0] - pa[0]) * t, pa[1] + (pb[1] - pa[1]) * t, pa[2] + (pb[2] - pa[2]) * t];
        // Bracketed false position (Illinois): puts the vertex on the true surface.
        let (mut lo, mut hi, mut fl, mut fh) = (0.0, 1.0, self.dist(a) - level, self.dist(b) - level);
        let mut t = 0.5;
        for _ in 0..12 {
            t = (lo * fh - hi * fl) / (fh - fl);
            let ft = self.f.eval(mix(t)).0 - level;
            if ft.abs() < 1e-5 { break }
            if (ft > 0.0) == (fh > 0.0) { hi = t; fh = ft; fl *= 0.5 } else { lo = t; fl = ft; fh *= 0.5 }
        }
        // Never right on the grid point, where crossings on its other edges would meet this one.
        (self.put(key, mix(t.clamp(0.005, 0.995))), wrap)
    }
    fn real(&self, v: Vx) -> V3 {
        let mut q = self.verts[v.0 as usize];
        q[0] += v.1 as f64 * self.turn;
        self.world(q)
    }
    /// A convex polygon, turned to face `out`. Both `out` and each vertex's `at` are in grid steps,
    /// where every tetrahedron is undistorted, so the answer is exact however squashed the cell.
    fn face(&mut self, poly: &[(Vx, V3)], out: V3) {
        if poly.len() < 3 { return }
        let mut n = [0.0; 3];
        for i in 1..poly.len() - 1 { let c = cross(sub(poly[i].1, poly[0].1), sub(poly[i + 1].1, poly[0].1)); n = [n[0] + c[0], n[1] + c[1], n[2] + c[2]] }
        // (angle, radius, z) is a left-handed frame.
        let flip = (dot(n, out) < 0.0) != self.round();
        // Split a quad along its shorter diagonal.
        let long = |a: usize, b: usize| { let d = sub(self.real(poly[a].0), self.real(poly[b].0)); dot(d, d) };
        let s = if poly.len() == 4 && long(0, 2) > long(1, 3) { 1 } else { 0 };
        let m = poly.len();
        for i in 1..m - 1 {
            let (a, b, c) = (poly[s].0, poly[(s + i) % m].0, poly[(s + i + 1) % m].0);
            self.tris.push(if flip { [a, c, b] } else { [a, b, c] });
            self.skin.push(self.sheet);
        }
    }
    /// A crossing with its place in grid steps, `t` of the way from `a` to `b`.
    fn mark(&mut self, a: Ix, b: Ix, up: bool, t: f64) -> (Vx, V3) {
        let at = [0, 1, 2].map(|k| a[k] as f64 + (b[k] as f64 - a[k] as f64) * t);
        (self.cross(a, b, up), at)
    }
    /// The level surface inside one tetrahedron.
    fn sheet(&mut self, t: &[Ix; 4], d: &[f64; 4], up: bool) {
        let level = if up { self.half } else { -self.half };
        let (mut hi, mut lo, mut nh, mut nl) = ([[0; 3]; 4], [[0; 3]; 4], 0, 0);
        for i in 0..4 { if d[i] > level { hi[nh] = t[i]; nh += 1 } else { lo[nl] = t[i]; nl += 1 } }
        if nh == 0 || nl == 0 { return }
        let mid = |v: &[Ix]| { let mut p = [[0.0; 3]; 4]; for (i, x) in v.iter().enumerate() { p[i] = steps(*x) } mean(&p[..v.len()]) };
        let (a, b) = (mid(&hi[..nh]), mid(&lo[..nl]));
        let out = if up { sub(a, b) } else { sub(b, a) };
        if nh == 2 {
            let poly = [self.mark(hi[0], lo[0], up, 0.5), self.mark(hi[0], lo[1], up, 0.5), self.mark(hi[1], lo[1], up, 0.5), self.mark(hi[1], lo[0], up, 0.5)];
            self.face(&poly, out);
        } else {
            let (one, rest) = if nh == 1 { (hi[0], lo) } else { (lo[0], hi) };
            let poly = [self.mark(one, rest[0], up, 0.5), self.mark(one, rest[1], up, 0.5), self.mark(one, rest[2], up, 0.5)];
            self.face(&poly, out);
        }
    }
    /// The part of a grid triangle in one band: -1 below the sheet, 0 inside it, 1 above it.
    fn cap(&mut self, t: [Ix; 3], band: i8, out: V3) {
        let side = |d: f64, h: f64| if d > h { 1i8 } else if d > -h { 0 } else { -1 };
        let mut poly = Vec::with_capacity(6);
        for i in 0..3 {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            let (sa, sb) = (side(self.dist(a), self.half), side(self.dist(b), self.half));
            if sa == band { let g = self.grid(a); poly.push((g, steps(a))) }
            // Crossings in the order the edge meets them that bound this band.
            let levels: &[bool] = match (sa, sb) { (-1, 0) | (0, -1) => &[false], (0, 1) | (1, 0) => &[true], (-1, 1) => &[false, true], (1, -1) => &[true, false], _ => &[] };
            for (i, &up) in levels.iter().enumerate() {
                if (up && band >= 0) || (!up && band <= 0) { let c = self.mark(a, b, up, (i + 1) as f64 / (levels.len() + 1) as f64); poly.push(c) }
            }
        }
        self.face(&poly, out);
    }
    /// A grid edge with every point where the sheet's surfaces meet it.
    fn chain(&mut self, ga: Ix, gb: Ix) -> Vec<(Vx, V3)> {
        let (da, db) = (self.dist(ga), self.dist(gb));
        let mut chain = vec![(self.grid(ga), steps(ga))];
        for (i, up) in (if da < db { [false, true] } else { [true, false] }).into_iter().enumerate() {
            let l = if up { self.half } else { -self.half };
            if (da > l) != (db > l) { let c = self.mark(ga, gb, up, (i + 1) as f64 / 3.0); chain.push(c) }
        }
        chain.push((self.grid(gb), steps(gb)));
        chain
    }
    /// The solid bottom or top: its outer face, and its sides up to the lattice. The inner face,
    /// between the sheet's ends, is made with the lattice's caps. A floor lies beyond the lattice
    /// and also closes the hollow.
    fn plate(&mut self, top: bool, solid: &Solid, floor: Option<Floor>, hollow: Option<[usize; 4]>) {
        let height = solid.height();
        let beyond = floor.map_or(0.0, |f| f.thick);
        let (k, z) = if top { (self.n[2], height + beyond) } else { (0, -beyond) };
        let down = [0.0, 0.0, if top { 1.0 } else { -1.0 }];
        let round = self.round();
        let corner = |s: &mut Self, p: Ix| {
            let (a, mut at) = (s.at(p), steps(p));
            let q = s.rest[a / (s.n[2] + 1)][top as usize];
            at[2] += down[2];
            let (from, _) = solid.radii(q[2]);
            let to = match floor { Some(f) if round => [f.radius * from[0] / from[1], f.radius], _ => solid.radii(z).0 };
            let spot = if round {
                let part = (q[1] - from[0]) / (from[1] - from[0]);
                [q[0], if p[1] == s.n[1] { to[1] } else { to[0] + (to[1] - to[0]) * part }, z]
            } else if from[1] > 0.0 { let m = to[1] / from[1]; [q[0] * m, q[1] * m, z] } else { [q[0], q[1], z] };
            ((s.put(Key::Plate(a as u32, top), spot), s.over(p)), at)
        };
        let [ni, nj, _] = self.n;
        let empty = |i: usize, j: usize| hollow.is_some_and(|[i0, i1, j0, j1]| i >= i0 && i < i1 && j >= j0 && j < j1);
        for i in 0..ni { for j in 0..nj {
            if empty(i, j) { continue }
            let quad = [[i, j, k], [i + 1, j, k], [i + 1, j + 1, k], [i, j + 1, k]].map(|p| corner(self, p));
            self.face(&quad, down);
        } }
        // Edges round the outside and round the hollow, each with a point on its solid side.
        let (mut outer, mut inner) = (Vec::new(), Vec::new());
        for i in 0..ni { outer.push(([i, nj, k], [i + 1, nj, k], [i, nj - 1, k])) }
        for i in 0..ni { if round { &mut inner } else { &mut outer }.push(([i, 0, k], [i + 1, 0, k], [i, 1, k])) }
        if !round { for j in 0..nj { outer.push(([0, j, k], [0, j + 1, k], [1, j, k])); outer.push(([ni, j, k], [ni, j + 1, k], [ni - 1, j, k])) } }
        if let Some([i0, i1, j0, j1]) = hollow {
            for i in i0..i1 { inner.push(([i, j0, k], [i + 1, j0, k], [i, j0 - 1, k])); inner.push(([i, j1, k], [i + 1, j1, k], [i, j1 + 1, k])) }
            for j in j0..j1 { inner.push(([i0, j, k], [i0, j + 1, k], [i0 - 1, j, k])); inner.push(([i1, j, k], [i1, j + 1, k], [i1 + 1, j, k])) }
        }
        if let Some(_) = floor {
            // The hollow's end, and the floor's far face under it, as fans from the middle.
            let centre = hollow.map_or([0.0; 2], |[i0, i1, j0, j1]| { let (a, b) = (self.q[self.at([i0, j0, k])], self.q[self.at([i1, j1, k])]); [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0] });
            let near = (self.put(Key::Middle(top, false), [centre[0], centre[1], if top { height } else { 0.0 }]), 0);
            let far = (self.put(Key::Middle(top, true), [centre[0], centre[1], z]), 0);
            for (ga, gb, _) in std::mem::take(&mut inner) {
                let mut at = match hollow { Some([i0, i1, j0, j1]) => [(i0 + i1) as f64 / 2.0, (j0 + j1) as f64 / 2.0, k as f64], None => [ga[0] as f64, -1.0, k as f64] };
                for w in self.chain(ga, gb).windows(2) { self.face(&[w[0], w[1], (near, at)], down.map(|c| -c)) }
                at[2] += down[2];
                let (c0, c1) = (corner(self, ga), corner(self, gb));
                self.face(&[c0, c1, (far, at)], down);
            }
        }
        for (ga, gb, within) in outer.into_iter().chain(inner) {
            let out = sub(steps(ga), steps(within));
            // The end's edge carries every point where the sheet meets it.
            let chain = self.chain(ga, gb);
            let (c0, c1) = (corner(self, ga), corner(self, gb));
            for w in chain.windows(2) { self.face(&[c0, w[0], w[1]], out) }
            self.face(&[c0, c1, chain[chain.len() - 1]], out);
        }
    }
}

/// The lattice's true surface, to put points on.
struct Surface<'a> { f: &'a Field, solid: &'a Solid, half: f64, polar: bool, ends: [f64; 2], reach: f64 }
impl Surface<'_> {
    fn flat(&self, w: V3) -> V3 { if self.polar { [w[1].atan2(w[0]), w[0].hypot(w[1]), w[2]] } else { w } }
    fn world(&self, g: V3) -> V3 { if self.polar { [g[1] * g[0].cos(), g[1] * g[0].sin(), g[2]] } else { g } }
    /// Moves a grid point onto a level. `hold` keeps it on the body faces it belongs to.
    fn settle(&self, mut g: V3, level: f64, hold: &Hold) -> Option<V3> {
        hold.fix(self, &mut g);
        for _ in 0..6 {
            let (v, mut d) = self.f.eval(g);
            let gap = v - level;
            if gap.abs() < 1e-4 { return Some(g) }
            hold.along(self, g, &mut d);
            let l = dot(d, d);
            // Along a face the surface may be met at a shallow angle; inside the body, never.
            if l < if hold.count() > 0 { 0.01 } else { 0.1 } || gap.abs() > self.reach * l.sqrt() { return None }
            g = [g[0] - gap * d[0] / l / if self.polar { g[1] } else { 1.0 }, g[1] - gap * d[1] / l, g[2] - gap * d[2] / l];
            hold.fix(self, &mut g);
        }
        ((self.f.eval(g).0 - level).abs() < 1e-3).then_some(g)
    }
    /// Where the surface is almost level with the face it meets, stepping down the gradient goes
    /// astray: looks for it straight across the side a-b instead, nearest first.
    fn seek(&self, a: V3, b: V3, hold: &Hold) -> Option<V3> {
        let along = sub(b, a);
        let len = dot(along, along).sqrt();
        if len < 0.1 { return None }
        let m = [0, 1, 2].map(|k| (a[k] + b[k]) / 2.0);
        let mut n = [0.0; 3];
        if hold.end.is_some() { n[2] = 1.0 }
        for k in 0..2 { if hold.side[k].is_some() { n[k] = 1.0 } }
        if let Some(k) = hold.wall { let (_, rise) = self.solid.radii(m[2]); let r = m[0].hypot(m[1]).max(1e-9); n = [m[0] / r, m[1] / r, -rise[k]] }
        let c = cross(along, n);
        let l = dot(c, c).sqrt();
        if l < 1e-9 { return None }
        let level = self.level(a);
        let at = |t: f64| { let mut g = self.flat([0, 1, 2].map(|k| m[k] + c[k] / l * t)); hold.fix(self, &mut g); g };
        let gap = |t: f64| self.f.eval(at(t)).0 - level;
        let start = gap(0.0);
        for i in 1..=12 { for way in [1.0, -1.0] {
            let (mut lo, mut hi) = (way * (i - 1) as f64 * 0.05 * len, way * i as f64 * 0.05 * len);
            if (gap(hi) > 0.0) == (start > 0.0) { continue }
            for _ in 0..24 { let mid = (lo + hi) / 2.0; if (gap(mid) > 0.0) == (start > 0.0) { lo = mid } else { hi = mid } }
            return Some(at(hi));
        } }
        None
    }
    fn inside(&self, g: V3) -> bool { self.solid.holds(g, self.polar, self.ends[0], self.ends[1]) }
    fn level(&self, w: V3) -> f64 { if self.f.eval(self.flat(w)).0 > 0.0 { self.half } else { -self.half } }
    /// Back onto the level the point came from.
    fn pull(&self, to: V3, was: V3) -> Option<V3> {
        let g = self.settle(self.flat(to), self.level(was), &Hold::default())?;
        self.inside(g).then(|| self.world(g))
    }
}
impl tidy::Truth for Surface<'_> {
    /// A point inside a cut face, moved but kept in that face.
    fn slide(&self, to: V3, was: V3) -> Option<V3> {
        let hold = Hold::of(self, was);
        if hold.count() != 1 { return None }
        let mut g = self.flat(to);
        hold.fix(self, &mut g);
        self.inside(g).then(|| self.world(g))
    }
    /// The surface's point halfway between two of its points; on a `rim`, where it meets a cut
    /// face, it stays on that face too.
    fn middle(&self, a: V3, b: V3, rim: bool) -> Option<V3> {
        let m = [0, 1, 2].map(|k| (a[k] + b[k]) / 2.0);
        if !rim { return self.pull(m, a) }
        let hold = Hold::of(self, a).both(&Hold::of(self, b));
        // Exactly one face: a corner of the body has no room to move, and none means it isn't a rim.
        if hold.count() != 1 { return None }
        let g = self.settle(self.flat(m), self.level(a), &hold).or_else(|| self.seek(a, b, &hold))?;
        self.inside(g).then(|| self.world(g))
    }
    fn facing(&self, at: V3, on: V3) -> V3 {
        let g = self.flat(at);
        let (_, d) = self.f.eval(g);
        // From (angle, radius, z) to x, y, z; outward is up the field on one side, down on the other.
        let d = if self.polar { let (s, c) = g[0].sin_cos(); [d[1] * c - d[0] * s, d[1] * s + d[0] * c, d[2]] } else { d };
        let l = dot(d, d).sqrt().max(1e-12) * self.level(on).signum();
        d.map(|x| x / l)
    }
}
impl tidy::Pull for Surface<'_> { fn pull(&self, to: V3, was: V3) -> Option<V3> { Surface::pull(self, to, was) } }
/// Body faces a point lies on: an end, a round wall (inner or outer), or a flat side by axis.
#[derive(Clone, Copy, Default)]
struct Hold { end: Option<usize>, wall: Option<usize>, side: [Option<f64>; 2] }
impl Hold {
    fn of(s: &Surface, w: V3) -> Hold {
        let near = |a: f64, b: f64| (a - b).abs() < 1e-7;
        let mut h = Hold { end: (0..2).find(|k| near(w[2], s.ends[*k])), ..Hold::default() };
        match *s.solid {
            Solid::Block { x, y, .. } => for (k, l) in [x, y].into_iter().enumerate() { h.side[k] = [-l / 2.0, l / 2.0].into_iter().find(|c| near(w[k], *c)) },
            Solid::Tube { x, y, inner: [x0, x1, y0, y1], .. } => for (k, l) in [[-x / 2.0, x / 2.0, x0, x1], [-y / 2.0, y / 2.0, y0, y1]].into_iter().enumerate() {
                let o = w[1 - k];
                let span = if k == 0 { [y0, y1] } else { [x0, x1] };
                // The hollow's faces only reach as far as the hollow.
                h.side[k] = l.into_iter().enumerate().find(|(i, c)| near(w[k], *c) && (*i < 2 || (o > span[0] - 1e-7 && o < span[1] + 1e-7))).map(|c| c.1);
            },
            _ => { let (r, _) = s.solid.radii(w[2]); let d = w[0].hypot(w[1]); h.wall = (0..2).find(|k| r[*k] > 0.0 && near(d, r[*k])) }
        }
        h
    }
    fn both(self, o: &Hold) -> Hold {
        Hold { end: self.end.filter(|_| self.end == o.end), wall: self.wall.filter(|_| self.wall == o.wall), side: [0, 1].map(|k| self.side[k].filter(|_| self.side[k] == o.side[k])) }
    }
    fn count(&self) -> usize { self.end.is_some() as usize + self.wall.is_some() as usize + self.side.iter().flatten().count() }
    fn fix(&self, s: &Surface, g: &mut V3) {
        if let Some(k) = self.end { g[2] = s.ends[k] }
        for k in 0..2 { if let Some(c) = self.side[k] { g[k] = c } }
        if let Some(k) = self.wall {
            let (r, _) = s.solid.radii(g[2]);
            if s.polar { g[1] = r[k] } else { let m = r[k] / g[0].hypot(g[1]); g[0] *= m; g[1] *= m }
        }
    }
    /// Takes out of a gradient what would leave the faces.
    fn along(&self, s: &Surface, g: V3, d: &mut V3) {
        if self.end.is_some() { d[2] = 0.0 }
        for k in 0..2 { if self.side[k].is_some() { d[k] = 0.0 } }
        if let Some(k) = self.wall {
            let (_, rise) = s.solid.radii(g[2]);
            let out = if s.polar { [0.0, 1.0, 0.0] } else { let r = g[0].hypot(g[1]); [g[0] / r, g[1] / r, 0.0] };
            slide(d, out, rise[k], self.end.is_some());
        }
    }
}

/// The distance from a grid line to the nearer of its neighbours.
fn close(line: &[f64], i: usize) -> f64 {
    let before = if i > 0 { line[i] - line[i - 1] } else { f64::MAX };
    before.min(if i + 1 < line.len() { line[i + 1] - line[i] } else { f64::MAX })
}

/// Takes out of `g` its part square to a round face: `out` points away from the axis and the face
/// moves out by `rise` per mm up. `level`: the point also stays at its height.
fn slide(g: &mut V3, out: V3, rise: f64, level: bool) {
    let n = if level { out } else { let l = 1f64.hypot(rise); [out[0] / l, out[1] / l, -rise / l] };
    let m = dot(*g, n);
    for k in 0..3 { g[k] -= m * n[k] }
}

/// A square's point (-1..1 each way) pressed into the unit disc, circles to circles.
fn disc(a: f64, b: f64) -> (f64, f64) {
    if a == 0.0 && b == 0.0 { return (0.0, 0.0) }
    let (r, t) = if a.abs() > b.abs() { (a, PI / 4.0 * b / a) } else { (b, PI / 2.0 - PI / 4.0 * a / b) };
    (r * t.cos(), r * t.sin())
}

/// Cells along a length: a whole number from two up, so both ends are cut alike.
pub fn fitted(len: f64, cell: f64) -> f64 { let n = (len / cell).round(); if n >= 2.0 { len / n } else { cell } }

pub fn build(p: &Params) -> Mesh {
    let height = p.solid.height();
    // The pattern lies where the whole body puts it; only what is kept of it shrinks with `trim`.
    let solid = p.solid.trimmed(p.trim);
    let wall = p.wall - p.trim;
    let end = |thick: f64, floor: &Option<Floor>| if thick > 0.0 || floor.is_some() { thick } else { p.trim / 2.0 };
    let (z0, z1) = (end(p.bottom, &p.floor[0]), height - end(p.top, &p.floor[1]));
    let split = |len: f64| (len / p.detail).round().max(3.0) as usize;
    // Wavenumber and phase along a length centred at `mid`: the ends always cut the pattern at
    // the same place in its cell.
    let wave = |len: f64, mid: f64| {
        let cell = fitted(len, p.cell);
        let even = ((len / cell).round() as i64) % 2 == 0 && (len / p.cell).round() >= 2.0;
        (TAU / cell, -TAU / cell * mid + if even { PI } else { 0.0 })
    };
    let (kz, fz) = wave(height, height / 2.0);
    // A hollow box's grid has a line along each face of the hollow; the cells between are left out.
    let (mut xs, mut ys, mut hollow) = (Vec::new(), Vec::new(), None);
    let ruled = |marks: &[f64]| {
        let (mut line, mut at) = (vec![marks[0]], vec![0]);
        for w in marks.windows(2) {
            let m = split(w[1] - w[0]);
            for i in 1..m { line.push(w[0] + (w[1] - w[0]) * i as f64 / m as f64) }
            line.push(w[1]);
            at.push(line.len() - 1);
        }
        (line, at)
    };
    let (mut laps, mut turn) = (1, 0.0);
    // A box's walls are a whole number of cells apart, middle to middle, so all of them cut the pattern alike.
    let (wide, deep) = match p.solid { Solid::Block { x, y, .. } => (x, y), Solid::Tube { x, y, inner: [x0, x1, y0, y1], .. } => ((x + x1 - x0) / 2.0, (y + y1 - y0) / 2.0), _ => (0.0, 0.0) };
    let (f, n) = match solid {
        Solid::Pipe { r_in, r_out, .. } => {
            let rm = (r_in + r_out) / 2.0;
            laps = (TAU * rm / p.cell).round().max(3.0) as usize;
            turn = TAU / laps as f64;
            let kr = TAU / p.cell;
            (Field { pattern: p.pattern, polar: true, k: [laps as f64, kr, kz], phase: [0.0, -kr * rm, fz], slope: None }, [split(turn * rm), split(r_out - r_in), split(z1 - z0)])
        }
        Solid::Block { x, y, .. } => {
            let ((kx, fx), (ky, fy)) = (wave(wide, 0.0), wave(deep, 0.0));
            xs = ruled(&[-x / 2.0, x / 2.0]).0;
            ys = ruled(&[-y / 2.0, y / 2.0]).0;
            (Field { pattern: p.pattern, polar: false, k: [kx, ky, kz], phase: [fx, fy, fz], slope: None }, [xs.len() - 1, ys.len() - 1, split(z1 - z0)])
        }
        Solid::Tube { x, y, inner: [x0, x1, y0, y1], .. } => {
            let ((kx, fx), (ky, fy)) = (wave(wide, 0.0), wave(deep, 0.0));
            let ((lx, ax), (ly, ay)) = (ruled(&[-x / 2.0, x0, x1, x / 2.0]), ruled(&[-y / 2.0, y0, y1, y / 2.0]));
            (xs, ys, hollow) = (lx, ly, Some([ax[1], ax[2], ay[1], ay[2]]));
            (Field { pattern: p.pattern, polar: false, k: [kx, ky, kz], phase: [fx, fy, fz], slope: None }, [xs.len() - 1, ys.len() - 1, split(z1 - z0)])
        }
        Solid::Rod { .. } | Solid::Cone { .. } => {
            let r = match solid { Solid::Cone { r, .. } => r[0].max(r[1]), Solid::Rod { r, .. } => r, _ => unreachable!() };
            let k = TAU / p.cell;
            let m = 2 * split(0.9 * r);
            (Field { pattern: p.pattern, polar: false, k: [k, k, kz], phase: [0.0, 0.0, fz], slope: None }, [m, m, split(z1 - z0)])
        }
        Solid::Cup { inner, outer, .. } => {
            let (m, l) = Solid::middle(inner, outer, height);
            let rm = (m[0] + m[1]) / 2.0;
            laps = (TAU * rm / p.cell).round().max(3.0) as usize;
            turn = TAU / laps as f64;
            let sin = (m[1] - m[0]) / l;
            let turns = |a: f64, b: f64, len: f64| if (b / a - 1.0).abs() < 1e-9 { len / a } else { (b / a).ln() * len / (b - a) };
            let whole = laps as f64 * turns(m[0], m[1], l);
            let cells = (whole / TAU).round();
            let (fit, start) = if cells >= 2.0 { (TAU * cells / whole, PI) } else { (1.0, -whole / 2.0) };
            let slope = Slope { r0: m[0], sin, cos: height / l, least: 0.3 * m[0].min(m[1]), fit };
            let (a, b) = (m[0] + (m[1] - m[0]) * z0 / height, m[0] + (m[1] - m[0]) * z1 / height);
            let up = rm * turns(a, b, (z1 - z0) * l / height);
            let thick = (outer[0] - inner[0] + outer[1] - inner[1]) / 2.0 * height / l;
            (Field { pattern: p.pattern, polar: true, k: [laps as f64, 0.0, 0.0], phase: [0.0, 0.0, start], slope: Some(slope) }, [split(turn * rm), split(thick * (rm / m[0].min(m[1])).sqrt()), split(up)])
        }
    };
    let f = Field { phase: [0, 1, 2].map(|k| f.phase[k] + p.shift[k]), ..f };
    let half = wall / 2.0;

    // Grid points. One very near the sheet's surface is nudged away from it (never off a body
    // face), so no sliver triangles form there.
    let rows = if turn > 0.0 { n[0] } else { n[0] + 1 };
    let (mut q, mut d) = (Vec::with_capacity(rows * (n[1] + 1) * (n[2] + 1)), Vec::with_capacity(rows * (n[1] + 1) * (n[2] + 1)));
    let part = |i: usize, n: usize, lo: f64, hi: f64| if i == n { hi } else { lo + (hi - lo) * i as f64 / n as f64 };
    // A tapered pipe's layers are closer together where its cells are smaller.
    let layer = |k: usize| match solid {
        Solid::Cup { inner, outer, .. } if k > 0 && k < n[2] => {
            let (m, _) = Solid::middle(inner, outer, height);
            let at = |z: f64| m[0] + (m[1] - m[0]) * z / height;
            let (a, b) = (at(z0), at(z1));
            let t = k as f64 / n[2] as f64;
            if (b / a - 1.0).abs() < 1e-6 { z0 + (z1 - z0) * t } else { z0 + (z1 - z0) * (a * (b / a).powf(t) - a) / (b - a) }
        }
        _ => part(k, n[2], z0, z1),
    };
    let square = !xs.is_empty();
    let mut rest = vec![[[0.0; 3]; 2]; rows * (n[1] + 1)];
    let widest = { let (a, _) = solid.radii(0.0); let (b, _) = solid.radii(height); a[1].max(b[1]) };
    for i in 0..rows { for j in 0..=n[1] {
        let (mut ei, mut ej) = (turn == 0.0 && (i == 0 || i == n[0]), j == 0 || j == n[1]);
        if let Some([i0, i1, j0, j1]) = hollow {
            if i > i0 && i < i1 && j > j0 && j < j1 { for _ in 0..=n[2] { q.push([0.0; 3]); d.push(0.0) } continue }
            ei |= i == i0 || i == i1;
            ej |= j == j0 || j == j1;
        }
        for k in 0..=n[2] {
            let z = layer(k);
            let (r, rise) = solid.radii(z);
            let (a, b) = if turn > 0.0 { (i as f64 * turn / n[0] as f64, part(j, n[1], r[0], r[1])) } else if square { (xs[i], ys[j]) } else { let (a, b) = disc(part(i, n[0], -1.0, 1.0), part(j, n[1], -1.0, 1.0)); (a * r[1], b * r[1]) };
            // How far a point may be nudged: less where the grid is finer.
            // On a shallow slope the rows are close together square to the face.
            let lean = 1.0 / 1f64.hypot(rise[0].abs().max(rise[1].abs()));
            let room = match solid {
                Solid::Cup { .. } => p.detail.min(b * turn / n[0] as f64).min((r[1] - r[0]) / n[1] as f64 * lean),
                Solid::Cone { .. } => p.detail * r[1] / widest * lean,
                _ if square => p.detail.min(close(&xs, i)).min(close(&ys, j)),
                _ => p.detail,
            }.min((z1 - z0) / n[2] as f64);
            let keep = 0.2 * room.min(wall);
            let mut g = [a, b, z];
            if k == 0 || k == n[2] { rest[i * (n[1] + 1) + j][(k > 0) as usize] = g }
            let (mut v, mut grad) = f.eval(g);
            for _ in 0..2 {
                let level = if v > 0.0 { half } else { -half };
                let gap = v - level;
                if gap.abs() >= keep { break }
                // On a body face, move along it only.
                let (r, rise) = solid.radii(g[2]);
                if k == 0 || k == n[2] { grad[2] = 0.0 }
                if turn > 0.0 { if ej { slide(&mut grad, [0.0, 1.0, 0.0], rise[(j > 0) as usize], k == 0 || k == n[2]) } }
                else if square { if ei { grad[0] = 0.0 } if ej { grad[1] = 0.0 } }
                else if ei || ej { slide(&mut grad, [g[0] / r[1], g[1] / r[1], 0.0], rise[1], k == 0 || k == n[2]) }
                let len2 = dot(grad, grad);
                if len2 < 1e-4 { break }
                let s = (keep * 1.02 * if gap >= 0.0 { 1.0 } else { -1.0 } - gap) / len2;
                // Along a face the surface may run nearly level with, only part of the way will do.
                let s = s * (0.4 * room / (s.abs() * len2.sqrt()).max(1e-12)).min(1.0);
                g = [g[0] + s * grad[0] / if turn > 0.0 { g[1] } else { 1.0 }, g[1] + s * grad[1], g[2] + s * grad[2]];
                // On a body face neighbours can be nudged toward each other: never past one another.
                if k == 0 || k == n[2] || ei || ej {
                    let from = [a, b, z];
                    let off = [(g[0] - a) * if turn > 0.0 { b } else { 1.0 }, g[1] - b, g[2] - z];
                    let far = dot(off, off).sqrt();
                    if far > 0.42 * room { g = [0, 1, 2].map(|i| from[i] + (g[i] - from[i]) * 0.42 * room / far) }
                }
                let (r, _) = solid.radii(g[2]);
                if turn > 0.0 { if ej { g[1] = r[(j > 0) as usize] } }
                else if !square && (ei || ej) { let m = r[1] / g[0].hypot(g[1]); g[0] *= m; g[1] *= m }
                (v, grad) = f.eval(g);
            }
            q.push(g);
            d.push(v);
        }
    } }
    let mut s = Grid { f: &f, half, n, turn, q, rest, d, ids: Map::default(), verts: Vec::new(), tris: Vec::new(), skin: Vec::new(), sheet: false };

    const PATHS: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
    let band = |d: f64| if d > half { 1i8 } else if d > -half { 0 } else { -1 };
    let solid_end = [p.bottom > 0.0 || p.floor[0].is_some(), p.top > 0.0 || p.floor[1].is_some()];
    let disc_grid = matches!(solid, Solid::Rod { .. } | Solid::Cone { .. });
    for i in 0..n[0] { for j in 0..n[1] { for k in 0..n[2] {
        // On a disc the tetrahedra are mirrored by quadrant, so none lies flat along the rim.
        let turned = [disc_grid && i < n[0] / 2, disc_grid && j < n[1] / 2, false];
        let empty = |i: usize, j: usize| hollow.is_some_and(|[i0, i1, j0, j1]| i >= i0 && i < i1 && j >= j0 && j < j1);
        if empty(i, j) { continue }
        // This cell's faces on the body's surface: the axis, the grid line, and which way is out.
        let faces = [
            (turn == 0.0 && (i == 0 || empty(i - 1, j)), 0, i, -1.0),
            (turn == 0.0 && (i + 1 == n[0] || empty(i + 1, j)), 0, i + 1, 1.0),
            (j == 0 || empty(i, j - 1), 1, j, -1.0),
            (j + 1 == n[1] || empty(i, j + 1), 1, j + 1, 1.0),
            (k == 0, 2, k, -1.0),
            (k + 1 == n[2], 2, k + 1, 1.0),
        ];
        let edge = faces.iter().any(|f| f.0);
        let spot = |bits: [usize; 3]| [i + (bits[0] ^ turned[0] as usize), j + (bits[1] ^ turned[1] as usize), k + bits[2]];
        let first = band(s.dist([i, j, k]));
        let same = (1..8).all(|m| band(s.dist([i + (m & 1), j + (m >> 1 & 1), k + (m >> 2)])) == first);
        if same && !edge { continue }
        for path in PATHS {
            let mut bits = [[0; 3]; 4];
            for m in 0..3 { bits[m + 1] = bits[m]; bits[m + 1][path[m]] = 1 }
            let t = bits.map(spot);
            if !same {
                let td = t.map(|x| s.dist(x));
                s.sheet = true;
                s.sheet(&t, &td, false);
                s.sheet(&t, &td, true);
                s.sheet = false;
            }
            if !edge { continue }
            for skip in 0..4 {
                let tri = [t[(skip + 1) % 4], t[(skip + 2) % 4], t[(skip + 3) % 4]];
                for (_, axis, line, way) in faces.iter().filter(|f| f.0) {
                    if tri.iter().any(|x| x[*axis] != *line) { continue }
                    let mut out = [0.0; 3];
                    out[*axis] = *way;
                    if *axis == 2 && solid_end[(*way > 0.0) as usize] {
                        // Against a solid end the sheet runs into the part; the end shows between.
                        let back = out.map(|c| -c);
                        s.cap(tri, -1, back);
                        s.cap(tri, 1, back);
                    } else { s.cap(tri, 0, out) }
                }
            }
        }
    } } }
    for top in [false, true] { if solid_end[top as usize] { s.plate(top, &solid, p.floor[top as usize], hollow) } }

    // Stamp a pipe's slice round.
    let m = s.verts.len();
    let mut points = Vec::with_capacity(m * laps);
    for c in 0..laps { for v in &s.verts { points.push(s.world([v[0] + c as f64 * turn, v[1], v[2]])) } }
    let mut tris = Vec::with_capacity(s.tris.len() * laps);
    // A floor's middle points are the same for every slice.
    let pins: Vec<u32> = s.ids.iter().filter(|(k, _)| matches!(k, Key::Middle(..))).map(|(_, v)| *v).collect();
    for c in 0..laps { for t in &s.tris { tris.push(t.map(|(v, w)| if pins.contains(&v) { v } else { (((c + w as usize) % laps) * m) as u32 + v })) } }
    let mut stray = 0.0;
    let mut skin = s.skin.repeat(laps);
    if p.tidy {
        let surface = Surface { f: &f, solid: &solid, half, polar: turn > 0.0, ends: [z0, z1], reach: p.detail };
        // Each step must leave the mesh closed. On very fine patterns one can, rarely, join two
        // triangles to a side that already has two: then that step is undone.
        type Parts = (Vec<V3>, Vec<[u32; 3]>, Vec<bool>);
        let guard = |parts: &mut Parts, step: &mut dyn FnMut(&mut Parts)| {
            let was = parts.clone();
            step(parts);
            let sound = tidy::closed(&parts.1);
            if !sound { *parts = was }
            sound
        };
        let even = |(p, t, s): &mut Parts| {
            tidy::unfold(p, t, s, &surface);
            tidy::smooth(p, t, s, |to, was| surface.pull(to, was));
        };
        let mut parts = (points, tris, skin);
        guard(&mut parts, &mut |x| even(x));
        if p.stray > 0.0 && !guard(&mut parts, &mut |x| { stray = tidy::refine(&mut x.0, &mut x.1, &mut x.2, p.stray, p.most, &surface); even(x) }) { stray = p.detail * p.detail / p.cell }
        guard(&mut parts, &mut |(p0, t, s)| { tidy::polish(p0, t, s, p.stray, &surface); tidy::unfold(p0, t, s, &surface) });
        (points, tris, skin) = parts;
    }
    drop(s);
    let (tris, skin, crumbs, lost, pieces) = drop_crumbs(&points, tris, skin);
    Mesh { points, tris, crumbs, lost, pieces, stray, skin }
}

/// Removes pieces joined to nothing that are under 2 % of the biggest one.
fn drop_crumbs(points: &[V3], tris: Vec<[u32; 3]>, skin: Vec<bool>) -> (Vec<[u32; 3]>, Vec<bool>, usize, f64, usize) {
    let mut up: Vec<u32> = (0..points.len() as u32).collect();
    fn root(up: &mut [u32], mut a: u32) -> u32 {
        while up[a as usize] != a { up[a as usize] = up[up[a as usize] as usize]; a = up[a as usize] }
        a
    }
    for t in &tris { for e in [t[1], t[2]] { let (a, b) = (root(&mut up, t[0]), root(&mut up, e)); if a != b { up[a as usize] = b } } }
    let mut vol: HashMap<u32, f64> = HashMap::new();
    for t in &tris {
        let r = root(&mut up, t[0]);
        *vol.entry(r).or_default() += dot(points[t[0] as usize], cross(points[t[1] as usize], points[t[2] as usize])) / 6.0;
    }
    let big = vol.values().cloned().fold(0.0, f64::max);
    let total: f64 = vol.values().sum();
    let loose = |v: &&f64| **v >= 0.0 && **v < 0.02 * big;
    let crumbs = vol.values().filter(loose).count();
    let lost = vol.values().filter(loose).sum::<f64>() / total.max(1e-9);
    let pieces = vol.values().filter(|v| **v >= 0.02 * big).count();
    if crumbs == 0 { return (tris, skin, 0, 0.0, pieces) }
    let (tris, skin) = tris.into_iter().zip(skin).filter(|(t, _)| { let v = vol[&root(&mut up, t[0])]; !(0.0..0.02 * big).contains(&v) }).unzip();
    (tris, skin, crumbs, lost, pieces)
}
