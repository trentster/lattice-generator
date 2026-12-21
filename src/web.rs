//! The Voronoi pattern: an irregular web of rounded holes.
//!
//! Points are scattered over the body's outer wall and eased apart; each owns the part of the
//! wall nearer to it than to any other, and its hole is that part drawn in by half a strand and
//! rounded. Distances are true on the wall: a straight or tapered pipe's wall lies flat without
//! stretching, a tapered one as part of a fan, so strands are equally thick all over.
use crate::sheet::P2;
use std::f64::consts::{PI, TAU};

/// A wall to cover. `s` runs up it, `t` along it (mm) or round it (radians).
#[derive(Clone, Copy, Debug)]
pub enum Wall {
    Flat { t: [f64; 2], s: [f64; 2] },
    /// Round the axis, closing on itself: the radius where `s` is 0, and its change per mm of `s`.
    Round { r: f64, grow: f64, s: [f64; 2] },
}
/// Holes as outlines in (t, s); and on a round wall the line up it that cuts between holes.
pub struct Web { pub holes: Vec<(P2, Vec<P2>)>, pub seam: Vec<P2> }

#[derive(Clone)]
struct Dice(u64);
impl Dice {
    fn new(seed: u64) -> Dice { let mut d = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5851_F42D_4C95_7F2D); for _ in 0..4 { d.next(); } d }
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// A cell's side: the line where `dot(n, p) = d`, and which neighbour lies beyond it (the point
/// and the laps between), or none at the wall's edge.
#[derive(Clone, Copy)]
struct Side { n: P2, d: f64, next: Option<(usize, i32)> }

/// The convex part on the near side of every line, each moved in by `inset(side)`. Corners, each
/// with the side that starts there.
fn clip(sides: &[Side], inset: impl Fn(&Side) -> f64, far: f64) -> Vec<(P2, usize)> {
    let mut poly: Vec<(P2, usize)> = vec![([-far, -far], usize::MAX), ([far, -far], usize::MAX), ([far, far], usize::MAX), ([-far, far], usize::MAX)];
    let mut out = Vec::with_capacity(12);
    for (k, side) in sides.iter().enumerate() {
        let d = side.d - inset(side);
        let at = |p: P2| side.n[0] * p[0] + side.n[1] * p[1] - d;
        if poly.iter().all(|c| at(c.0) <= 0.0) { continue }
        out.clear();
        for i in 0..poly.len() {
            let ((a, own), (b, _)) = (poly[i], poly[(i + 1) % poly.len()]);
            let (fa, fb) = (at(a), at(b));
            let cross = || { let t = fa / (fa - fb); [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t] };
            if fa <= 0.0 { out.push((a, own)); if fb > 0.0 { out.push((cross(), k)) } }
            else if fb <= 0.0 { out.push((cross(), own)) }
        }
        std::mem::swap(&mut poly, &mut out);
        if poly.len() < 3 { return vec![] }
    }
    poly
}

impl Wall {
    fn s(&self) -> [f64; 2] { match *self { Wall::Flat { s, .. } | Wall::Round { s, .. } => s } }
    fn area(&self) -> f64 {
        match *self { Wall::Flat { t, s } => (t[1] - t[0]) * (s[1] - s[0]), Wall::Round { r, grow, s } => TAU * (r + grow * (s[0] + s[1]) / 2.0) * (s[1] - s[0]) }
    }
    /// Where `q` lies seen from `p`, the wall laid flat: along, and up the slope.
    fn seen(&self, p: P2, q: P2) -> P2 {
        match *self {
            Wall::Flat { .. } => [q[0] - p[0], q[1] - p[1]],
            Wall::Round { r, grow, .. } => {
                let (a, b, turn) = (r + grow * p[1], r + grow * q[1], q[0] - p[0]);
                if grow.abs() < 1e-6 { return [a * turn, q[1] - p[1]] }
                let (s, c) = (turn * grow).sin_cos();
                // Distances from the fan's centre are radius / grow.
                [b / grow * s, (b * c - a) / grow]
            }
        }
    }
    /// The wall's point seen from `p` at `v`.
    fn point(&self, p: P2, v: P2) -> P2 {
        match *self {
            Wall::Flat { .. } => [p[0] + v[0], p[1] + v[1]],
            Wall::Round { r, grow, .. } => {
                let a = r + grow * p[1];
                if grow.abs() < 1e-6 { return [p[0] + v[0] / a, p[1] + v[1]] }
                let (x, y) = (v[0] * grow, a + v[1] * grow);
                [p[0] + x.atan2(y) / grow, (x.hypot(y) - r) / grow]
            }
        }
    }
    /// Every cell's sides, the points being `seeds`, about `size` apart.
    fn cells(&self, seeds: &[P2], size: f64) -> Vec<Vec<Side>> {
        let s = self.s();
        // Boxes by height, then sorted round: near points are found row by row.
        let rows = ((s[1] - s[0]) / size).ceil().max(1.0) as usize;
        let row = |q: f64| (((q - s[0]) / (s[1] - s[0]) * rows as f64).max(0.0) as usize).min(rows - 1);
        let mut by: Vec<Vec<(f64, usize)>> = vec![Vec::new(); rows];
        for (i, q) in seeds.iter().enumerate() { by[row(q[1])].push((q[0], i)) }
        for b in &mut by { b.sort_by(|a, b| a.0.total_cmp(&b.0)) }
        let laps: &[i32] = if matches!(self, Wall::Round { .. }) { &[-1, 0, 1] } else { &[0] };
        let mut near: Vec<(f64, P2, usize, i32)> = Vec::new();
        seeds.iter().enumerate().map(|(i, p)| {
            let mut reach = 3.0 * size;
            loop {
                near.clear();
                let wide = match *self { Wall::Flat { .. } => reach, Wall::Round { r, grow, s } => reach / (r + grow * s[0]).min(r + grow * s[1]).min(r + grow * p[1]) };
                for b in &by[row(p[1] - reach)..=row(p[1] + reach)] { for &lap in laps {
                    let off = lap as f64 * TAU;
                    let from = b.partition_point(|q| q.0 + off < p[0] - wide);
                    for q in b[from..].iter().take_while(|q| q.0 + off <= p[0] + wide) {
                        if q.1 == i && lap == 0 { continue }
                        // Past a quarter turn of the fan is behind, never next door.
                        if let Wall::Round { grow, .. } = *self && ((q.0 + off - p[0]) * grow).abs() > PI / 2.0 { continue }
                        let v = self.seen(*p, [q.0 + off, seeds[q.1][1]]);
                        let l = v[0].hypot(v[1]);
                        if l > 1e-9 && l <= reach { near.push((l, v, q.1, lap)) }
                    }
                } }
                near.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut sides: Vec<Side> = near.iter().map(|(l, v, j, lap)| Side { n: [v[0] / l, v[1] / l], d: l / 2.0, next: Some((*j, *lap)) }).collect();
                sides.push(Side { n: [0.0, -1.0], d: p[1] - s[0], next: None });
                sides.push(Side { n: [0.0, 1.0], d: s[1] - p[1], next: None });
                if let Wall::Flat { t, .. } = *self {
                    sides.push(Side { n: [-1.0, 0.0], d: p[0] - t[0], next: None });
                    sides.push(Side { n: [1.0, 0.0], d: t[1] - p[0], next: None });
                }
                let poly = clip(&sides, |_| 0.0, 1e4);
                let far = poly.iter().map(|c| c.0[0].hypot(c.0[1])).fold(0.0, f64::max);
                // Points further than twice the farthest corner can't cut it.
                if 2.0 * far <= reach || reach > 40.0 * size {
                    let mut used: Vec<usize> = poly.iter().map(|c| c.1).filter(|k| *k != usize::MAX).collect();
                    used.sort_unstable();
                    used.dedup();
                    return used.into_iter().map(|k| sides[k]).collect();
                }
                reach = (2.02 * far).min(2.0 * reach).max(1.2 * reach);
            }
        }).collect()
    }
}

/// How many holes of this size the wall takes.
pub fn count(wall: &Wall, hole: f64, strand: f64) -> f64 { wall.area() / (0.866 * (hole + strand).powi(2)) }

/// Covers the wall: holes about `hole` across with `strand` mm between. Outlines turn by at most
/// 12 degrees at a point and have no piece longer than `step`.
pub fn cover(wall: &Wall, hole: f64, strand: f64, seed: u64, step: f64) -> Web {
    let size = hole + strand;
    let least = if matches!(wall, Wall::Round { .. }) { 4.0 } else { 1.0 };
    let n = count(wall, hole, strand).round().max(least) as usize;
    let s = wall.s();
    let mut dice = Dice::new(seed);
    // Best of several throws keeps points apart from the start; three rounds of easing do the rest.
    let throw = |dice: &mut Dice| -> P2 {
        loop {
            let q = [dice.next(), s[0] + (s[1] - s[0]) * dice.next()];
            match *wall {
                Wall::Flat { t, .. } => return [t[0] + (t[1] - t[0]) * q[0], q[1]],
                Wall::Round { r, grow, .. } => {
                    let at = |s: f64| r + grow * s;
                    if dice.next() * at(s[0]).max(at(s[1])) <= at(q[1]) { return [TAU * q[0], q[1]] }
                }
            }
        }
    };
    let mut seeds: Vec<P2> = (0..n).map(|_| throw(&mut dice)).collect();
    for _ in 0..4 {
        let cells = wall.cells(&seeds, size);
        for (p, sides) in seeds.iter_mut().zip(&cells) {
            let poly = clip(sides, |_| 0.0, 1e4);
            if poly.len() < 3 { continue }
            let (mut area, mut m) = (0.0, [0.0; 2]);
            for i in 0..poly.len() {
                let (a, b) = (poly[i].0, poly[(i + 1) % poly.len()].0);
                let w = a[0] * b[1] - b[0] * a[1];
                area += w;
                for k in 0..2 { m[k] += w * (a[k] + b[k]) / 3.0 }
            }
            if area <= 0.0 { continue }
            let mut q = wall.point(*p, [m[0] / area, m[1] / area]);
            if matches!(wall, Wall::Round { .. }) { q[0] = q[0].rem_euclid(TAU) }
            q[1] = q[1].clamp(s[0], s[1]);
            *p = q;
        }
    }
    let cells = wall.cells(&seeds, size);
    let mut holes = Vec::with_capacity(n);
    // The line up the wall: where a cell meets one whose point lies before the start of the lap.
    let mut seam: Vec<[P2; 2]> = Vec::new();
    for (p, sides) in seeds.iter().zip(&cells) {
        let poly = clip(sides, |_| 0.0, 1e4);
        for (i, (a, k)) in poly.iter().enumerate() {
            if *k == usize::MAX || !matches!(sides[*k].next, Some((_, -1))) { continue }
            // On a tapered wall a cell's side is an arc, as the holes' edges are: followed in short
            // pieces, so a hole beside the seam never bulges past it.
            let (a, b) = (*a, poly[(i + 1) % poly.len()].0);
            let m = ((b[0] - a[0]).hypot(b[1] - a[1]) / (0.1 * size).min(step)).ceil().clamp(1.0, 64.0) as usize;
            let at = |j: usize| { let t = j as f64 / m as f64; wall.point(*p, [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]) };
            for j in 0..m { let (a, b) = (at(j), at(j + 1)); seam.push(if a[1] <= b[1] { [a, b] } else { [b, a] }) }
        }
        let edge = |x: &Side| if x.next.is_some() { strand / 2.0 } else { 0.0 };
        // The biggest circle that fits sets how far the corners are rounded.
        let (mut lo, mut hi) = (0.0, size);
        for _ in 0..24 { let m = (lo + hi) / 2.0; if clip(sides, |x| edge(x) + m, 1e4).len() >= 3 { lo = m } else { hi = m } }
        // Too small to be a hole anyone would want: left solid.
        if lo < 0.12 * hole || lo < 0.2 { continue }
        let round = 0.65 * lo;
        let poly = clip(sides, |x| edge(x) + round, 1e4);
        if poly.len() < 3 { continue }
        let mut ring: Vec<P2> = Vec::with_capacity(48);
        for i in 0..poly.len() {
            // The corner's arc, then the straight side after it.
            let (before, after) = (sides[poly[(i + poly.len() - 1) % poly.len()].1].n, sides[poly[i].1].n);
            let from = before[1].atan2(before[0]);
            let turn = (after[1].atan2(after[0]) - from).rem_euclid(TAU);
            let m = (turn / (PI / 15.0)).ceil().max(1.0) as usize;
            let c = poly[i].0;
            for j in 0..=m { let (y, x) = (from + turn * j as f64 / m as f64).sin_cos(); ring.push([c[0] + round * x, c[1] + round * y]) }
        }
        let mut line: Vec<P2> = Vec::with_capacity(ring.len() + 8);
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            if l < 1e-3 * size { continue }
            let m = (l / step).ceil().max(1.0) as usize;
            for j in 0..m { let t = j as f64 / m as f64; line.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]) }
        }
        // On a tapered wall its edge is an arc; nothing may cross it.
        let line: Vec<P2> = line.into_iter().map(|v| { let q = wall.point(*p, v); [q[0], q[1].clamp(s[0], s[1])] }).collect();
        let mut tidy: Vec<P2> = Vec::with_capacity(line.len());
        for q in line { if tidy.last() != Some(&q) && tidy.first() != Some(&q) { tidy.push(q) } }
        if tidy.len() >= 3 { holes.push((*p, tidy)) }
    }
    seam.sort_by(|a, b| (a[0][1] + a[1][1]).total_cmp(&(b[0][1] + b[1][1])));
    let mut line: Vec<P2> = Vec::new();
    for e in seam { for q in e { if line.last().is_none_or(|l| { let v = wall.seen(*l, q); v[0].hypot(v[1]) > 1e-4 * size }) { line.push(q) } } }
    Web { holes, seam: line }
}


#[cfg(test)]
mod tests {
    use super::*;
    /// Nowhere is a strand thinner than asked, and holes come out about the size asked.
    #[test]
    fn strands_keep_their_thickness() {
        for (wall, hole, strand) in [
            (Wall::Round { r: 60.0, grow: 0.0, s: [3.0, 97.0] }, 12.0, 2.0), (Wall::Round { r: 60.0, grow: -0.4, s: [3.0, 110.0] }, 9.0, 1.5),
            (Wall::Round { r: 20.0, grow: 0.9, s: [2.0, 80.0] }, 14.0, 3.0), (Wall::Round { r: 15.0, grow: 0.0, s: [2.0, 40.0] }, 18.0, 2.0), (Wall::Flat { t: [2.0, 98.0], s: [3.0, 57.0] }, 8.0, 1.2),
        ] {
            for seed in 0..20 {
                let w = cover(&wall, hole, strand, seed, 1.0);
                let mut least = f64::MAX;
                let mut total = 0.0;
                for (i, (c, a)) in w.holes.iter().enumerate() {
                    let flat: Vec<P2> = a.iter().map(|q| wall.seen(*c, *q)).collect();
                    total += (0..flat.len()).map(|k| { let (p, q) = (flat[k], flat[(k + 1) % flat.len()]); p[0] * q[1] - q[0] * p[1] }).sum::<f64>() / 2.0;
                    for (j, (_, b)) in w.holes.iter().enumerate() { if i != j { for p in a { for q in b {
                        let mut q = *q;
                        if let Wall::Round { .. } = wall { q[0] += ((p[0] - q[0]) / TAU).round() * TAU }
                        let v = wall.seen(*p, q);
                        least = least.min(v[0].hypot(v[1]));
                    } } } }
                }
                let across = (4.0 * total / w.holes.len() as f64 / PI).sqrt();
                if seed == 0 { println!("{wall:?}: {} holes, {across:.1} mm for {hole}, strands from {least:.3} for {strand}", w.holes.len()) }
                assert!(least > strand - 1e-6, "{wall:?} {seed}: {least}");
                assert!(across > 0.8 * hole && across < 1.2 * hole, "{wall:?} {seed}: {across}");
            }
        }
    }
}
