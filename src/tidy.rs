//! Smooths the pattern's own surface once the mesh is whole: where two of its triangles meet at
//! a sharp turn, the pair is split along its other diagonal if that bends less, and points are
//! eased along the surface. SolidCraft draws a line wherever two triangles turn 30 degrees, so
//! without this a tightly curved pattern comes out covered in short black lines. The cut faces,
//! their edges, and which point joins which piece stay as they are, so the mesh stays closed.
use crate::mesher::{V3, cross, dot, sub};

/// What the surface should be.
pub trait Truth {
    /// The surface's point halfway between two of its points; on a `rim`, a cut face's edge, it
    /// stays on that face too. None where there is none to be had.
    fn middle(&self, a: V3, b: V3, rim: bool) -> Option<V3>;
    /// A point inside a cut face, moved but kept in that face.
    fn slide(&self, to: V3, was: V3) -> Option<V3>;
    /// Which way the surface that `on` belongs to faces near `at`.
    fn facing(&self, at: V3, on: V3) -> V3;
}

/// A point near the surface put back on it.
pub trait Pull { fn pull(&self, to: V3, was: V3) -> Option<V3>; }

const NONE: u32 = u32::MAX;
/// Turns worth mending, as a cosine: 18 degrees.
const STEEP: f64 = 0.951;
/// Turns that show as a line in SolidCraft, with a little to spare: 28 degrees.
const SHARP: f64 = 0.883;

fn normal(p: &[V3], t: [u32; 3]) -> V3 {
    let [a, b, c] = t.map(|i| p[i as usize]);
    let n = cross(sub(b, a), sub(c, a));
    let l = dot(n, n).sqrt();
    if l > 0.0 { n.map(|x| x / l) } else { [0.0; 3] }
}
/// Twice the area over the square of the longest side: 0.87 for an even triangle, 0 for a sliver.
fn shape(p: &[V3], t: [u32; 3]) -> f64 {
    let [a, b, c] = t.map(|i| p[i as usize]);
    let (u, v, w) = (sub(b, a), sub(c, a), sub(c, b));
    let n = cross(u, v);
    dot(n, n).sqrt() / dot(u, u).max(dot(v, v)).max(dot(w, w)).max(1e-30)
}
fn next(h: u32) -> u32 { if h % 3 == 2 { h - 2 } else { h + 1 } }

/// Triangles with each side's partner in the neighbouring triangle.
struct Net<'a> { p: &'a mut [V3], t: &'a mut [[u32; 3]], twin: Vec<u32>, skin: &'a [bool] }
impl Net<'_> {
    fn from(&self, h: u32) -> u32 { self.t[h as usize / 3][h as usize % 3] }
    fn face(&self, h: u32) -> V3 { normal(self.p, self.t[h as usize / 3]) }
    /// Both triangles at this side belong to the pattern's surface.
    fn inner(&self, h: u32) -> bool { let g = self.twin[h as usize]; g != NONE && self.skin[h as usize / 3] && self.skin[g as usize / 3] }
    fn bend(&self, h: u32) -> f64 { dot(self.face(h), self.face(self.twin[h as usize])) }
    /// Whether some side runs from the start of `h` to `v`; walks the triangles round the start.
    fn reaches(&self, h: u32, v: u32) -> bool {
        let mut k = h;
        for _ in 0..64 {
            let n = next(k);
            if self.from(n) == v || self.from(next(n)) == v { return true }
            k = self.twin[next(n) as usize];
            if k == NONE { return true }
            if k == h { return false }
        }
        true
    }
    /// Splits the pair at `h` the other way if the sharpest of its five turns gets gentler.
    fn flip(&mut self, h: u32) -> bool {
        let g = self.twin[h as usize];
        let (h1, g1) = (next(h), next(g));
        let (h2, g2) = (next(h1), next(g1));
        let (a, b, c, d) = (self.from(h), self.from(g), self.from(h2), self.from(g2));
        let rim = [h1, h2, g1, g2];
        // Turns against the cut faces don't count: those corners are meant to be there.
        let worst = |s: &Self, pair: [V3; 2], owner: [usize; 4]| {
            let mut m = dot(pair[0], pair[1]);
            for (e, o) in rim.iter().zip(owner) { if s.inner(*e) { m = m.min(dot(pair[o], s.face(s.twin[*e as usize]))) } }
            m
        };
        let old = [self.face(h), self.face(g)];
        // a-b becomes c-d: triangles (c, d, b) and (d, c, a).
        let (one, two) = ([c, d, b], [d, c, a]);
        let new = [normal(self.p, one), normal(self.p, two)];
        if new.iter().any(|n| dot(*n, old[0]) < 0.2 || dot(*n, old[1]) < 0.2) { return false }
        let floor = 0.5 * shape(self.p, self.t[h as usize / 3]).min(shape(self.p, self.t[g as usize / 3]));
        if shape(self.p, one).min(shape(self.p, two)) < floor.min(0.15) { return false }
        // b-c, c-a, a-d, d-b.
        if worst(self, new, [0, 1, 1, 0]) < worst(self, old, [0, 0, 1, 1]) + 1e-3 { return false }
        if self.reaches(h2, d) { return false }
        self.turn(h, one, two);
        true
    }
    /// Puts the two triangles at `h` in place as `one` (c, d, b) and `two` (d, c, a).
    fn turn(&mut self, h: u32, one: [u32; 3], two: [u32; 3]) {
        let g = self.twin[h as usize];
        let t = [next(h), next(next(h)), next(g), next(next(g))].map(|e| self.twin[e as usize]);
        let (x, y) = (h / 3 * 3, g / 3 * 3);
        (self.t[h as usize / 3], self.t[g as usize / 3]) = (one, two);
        for (k, m) in [(x, y), (x + 1, t[3]), (x + 2, t[0]), (y + 1, t[1]), (y + 2, t[2])] {
            self.twin[k as usize] = m;
            if m != NONE { self.twin[m as usize] = k }
        }
    }
}

/// `skin`: which triangles are the pattern's surface rather than a cut face. `pull` puts a point
/// near that surface back on it.
pub fn smooth(p: &mut [V3], t: &mut [[u32; 3]], skin: &[bool], pull: impl Fn(V3, V3) -> Option<V3>) { smooth_near(p, t, skin, pull, None) }

/// `near`: only at sides from these points; all of them when there is none.
fn smooth_near(p: &mut [V3], t: &mut [[u32; 3]], skin: &[bool], pull: impl Fn(V3, V3) -> Option<V3>, near: Option<&[bool]>) {
    let twin = pair(t);
    // Points on a cut face's edge stay put.
    let mut fixed = vec![false; p.len()];
    for (x, s) in t.iter().zip(skin) { if !s { for v in x { fixed[*v as usize] = true } } }
    let mut net = Net { p, t, twin, skin };
    for round in 0..6 {
        let steep: Vec<u32> = (0..net.twin.len() as u32).filter(|h| near.is_none_or(|n| n[net.from(*h) as usize] || n[net.from(next(*h)) as usize]) && net.twin[*h as usize] != NONE && *h < net.twin[*h as usize] && net.inner(*h) && net.bend(*h) < STEEP).collect();
        if steep.is_empty() { break }
        let mut turned = 0;
        for h in &steep { if net.twin[*h as usize] != NONE && net.inner(*h) && net.bend(*h) < STEEP && net.flip(*h) { turned += 1 } }
        if round == 5 { break }
        // Ease the points round what is still steep.
        let mut todo: Vec<u32> = Vec::new();
        for h in &steep { if net.inner(*h) && net.bend(*h) < STEEP { let k = net.twin[*h as usize]; todo.extend([*h, k, next(next(*h)), next(next(k))]) } }
        todo.sort_unstable_by_key(|h| net.from(*h));
        todo.dedup_by_key(|h| net.from(*h));
        for h in &todo { ease(&mut net, *h, &fixed, &pull) }
        if turned == 0 && todo.is_empty() { break }
    }
}

/// Moves the point at the start of `h` toward the middle of its neighbours, along the surface,
/// if that makes its sharpest turn gentler and folds nothing.
fn ease(net: &mut Net, h: u32, fixed: &[bool], pull: &impl Fn(V3, V3) -> Option<V3>) {
    let v = net.from(h);
    if fixed[v as usize] { return }
    let mut fan = Vec::with_capacity(8);
    let mut k = h;
    loop {
        fan.push(k);
        k = net.twin[next(next(k)) as usize];
        if k == NONE || fan.len() > 32 { return }
        if k == h { break }
    }
    let was = net.p[v as usize];
    let mut mid = [0.0; 3];
    for k in &fan { let q = net.p[net.from(next(*k)) as usize]; for i in 0..3 { mid[i] += q[i] / fan.len() as f64 } }
    let look = |net: &Net| {
        let mut turn = 1f64;
        let mut thin = 1f64;
        let mut near = f64::MAX;
        for k in &fan {
            for e in [*k, next(*k)] { if net.inner(e) { turn = turn.min(net.bend(e)) } }
            thin = thin.min(shape(net.p, net.t[*k as usize / 3]));
            let d = sub(net.p[v as usize], net.p[net.from(next(*k)) as usize]);
            near = near.min(dot(d, d).sqrt());
        }
        (turn, thin, near)
    };
    let old: Vec<V3> = fan.iter().map(|k| net.face(*k)).collect();
    let (turn, thin, near) = look(net);
    for step in [0.8, 0.4] {
        let to = [0, 1, 2].map(|i| was[i] + (mid[i] - was[i]) * step);
        let Some(to) = pull(to, was) else { continue };
        net.p[v as usize] = to;
        let (t, s, n) = look(net);
        if t > turn + 1e-3 && s > thin.min(0.1) && n > near.clamp(0.001, 0.01) && fan.iter().zip(&old).all(|(k, n)| dot(net.face(*k), *n) > 0.3) { return }
    }
    net.p[v as usize] = was;
}

/// Clears the crowded spots that easing can't: where the surface runs out at a shallow angle into
/// a cut face, tiny triangles are left at odds with each other. A point of each is merged into a
/// neighbour when the triangles that stay face the right way and keep to the true surface.
pub fn polish(p: &mut [V3], t: &mut Vec<[u32; 3]>, skin: &mut Vec<bool>, stray: f64, truth: &(impl Truth + Pull)) {
    let (mut before, mut idle, mut spare) = (usize::MAX, 0, 40_000usize);
    for _ in 0..12 {
        let twin = pair(t);
        let net = Net { p, t, twin, skin };
        let mut odd: Vec<u32> = (0..net.twin.len() as u32).filter(|h| net.twin[*h as usize] != NONE && net.inner(*h) && net.bend(*h) < SHARP).map(|h| h / 3).collect();
        odd.dedup();
        // Not worth another round once it stops helping.
        idle = if odd.len() * 20 > before.saturating_mul(19) { idle + 1 } else { 0 };
        // Nor worth starting on a lattice so fine that they are everywhere: it would take minutes.
        if odd.is_empty() || idle == 4 || odd.len() > spare { break }
        spare -= odd.len();
        before = odd.len();
        let was = t.len();
        let mut open = vec![false; t.len()];
        let mut near = vec![false; p.len()];
        for i in &odd { for v in t[*i as usize] { near[v as usize] = true } }
        let shifted = nudge(p, t, skin, &odd, truth);
        merge(p, t, skin, &odd, &mut open, truth, Some(2.5 * if stray > 0.0 { stray.max(0.01) } else { 0.03 }));
        smooth_near(p, t, skin, |to, was| truth.pull(to, was), Some(&near));
        if t.len() == was && shifted == 0 { break }
    }
}

/// Tries the points round each sharp turn in several places nearby and keeps the gentlest.
fn nudge(p: &mut [V3], t: &mut [[u32; 3]], skin: &[bool], odd: &[u32], truth: &(impl Truth + Pull)) -> usize {
    let mut fixed = vec![false; p.len()];
    for (x, s) in t.iter().zip(skin) { if !s { for v in x { fixed[*v as usize] = true } } }
    let twin = pair(t);
    let net = Net { p, t, twin, skin };
    let mut moved = 0;
    for i in odd { for k in 0..3 {
        let h = i * 3 + k;
        let v = net.from(h) as usize;
        let (mut fan, mut e) = (Vec::with_capacity(8), h);
        let whole = loop { fan.push(e); e = net.twin[next(next(e)) as usize]; if e == NONE || fan.len() > 32 { break false } if e == h { break true } };
        if !whole { continue }
        // The sharpest turn at the point's own sides and across from it, and its thinnest triangle.
        let look = |net: &Net| {
            let (mut turn, mut thin) = (1f64, 1f64);
            for k in &fan {
                for e in [*k, next(*k)] { if net.inner(e) { turn = turn.min(net.bend(e)) } }
                thin = thin.min(shape(net.p, net.t[*k as usize / 3]));
            }
            (turn, thin)
        };
        let was = net.p[v];
        let old: Vec<V3> = fan.iter().map(|k| net.face(*k)).collect();
        let (turn, thin) = look(&net);
        if turn > SHARP { continue }
        let ring: Vec<V3> = fan.iter().map(|k| net.p[net.from(next(*k)) as usize]).collect();
        let mid = [0, 1, 2].map(|e| ring.iter().map(|q| q[e]).sum::<f64>() / ring.len() as f64);
        let mut best = (turn + 2e-3, was);
        // A point on a cut face's edge goes along that edge only.
        let tries: Vec<(V3, [f64; 3])> = if fixed[v] {
            let along: Vec<V3> = fan.iter().zip(&ring).filter(|(k, _)| { let g = net.twin[**k as usize]; net.skin[**k as usize / 3] != net.skin[g as usize / 3] }).map(|(_, q)| *q).collect();
            if along.len() != 2 { continue }
            along.into_iter().map(|q| (q, [0.4, 0.2, 0.1])).collect()
        } else { std::iter::once((mid, [1.0, 0.6, 0.25])).chain(ring.iter().map(|q| (*q, [0.5, 0.3, 0.12]))).collect() };
        'tries: for (to, steps) in tries { for step in steps {
            // Gentle enough.
            if best.0 > 0.92 { break 'tries }
            let to = [0, 1, 2].map(|e| was[e] + (to[e] - was[e]) * step);
            let Some(to) = (if fixed[v] { truth.middle(was, [0, 1, 2].map(|e| 2.0 * to[e] - was[e]), true) } else { truth.pull(to, was) }) else { continue };
            net.p[v] = to;
            let (b, s) = look(&net);
            if b > best.0 && s > thin.min(0.05) && fan.iter().zip(&old).all(|(k, n)| dot(net.face(*k), *n) > 0.3) { best = (b, to) }
        } }
        net.p[v] = best.1;
        moved += (best.1 != was) as usize;
    } }
    moved
}

/// Opens out triangles of the cut faces that lie folded over their neighbours. Flat as they are,
/// nothing sticks out, but SolidCraft draws a line round each. Sides are turned where that
/// unfolds both triangles; otherwise a point inside the face slides to where all face one way.
pub fn unfold(p: &mut [V3], t: &mut [[u32; 3]], skin: &[bool], truth: &impl Truth) {
    let twin = pair(t);
    let mut net = Net { p, t, twin, skin };
    let cap = |net: &Net, h: u32| { let g = net.twin[h as usize]; g != NONE && !net.skin[h as usize / 3] && !net.skin[g as usize / 3] };
    let area = |net: &Net, h: u32| { let [a, b, c] = net.t[h as usize / 3].map(|i| net.p[i as usize]); cross(sub(b, a), sub(c, a)) };
    let ring = |net: &Net, h: u32| {
        let (mut fan, mut k, mut whole) = (Vec::with_capacity(8), h, true);
        loop {
            fan.push(k);
            whole &= cap(net, k);
            k = net.twin[next(next(k)) as usize];
            if k == NONE || fan.len() > 32 { whole = false; break }
            if k == h { break }
        }
        (fan, whole)
    };
    for _ in 0..8 {
        let folded: Vec<u32> = (0..net.t.len() as u32).filter(|i| !net.skin[*i as usize] && (0..3).any(|k| cap(&net, i * 3 + k) && net.bend(i * 3 + k) < 0.0)).collect();
        if folded.is_empty() { break }
        let mut done = 0;
        for i in folded {
            // Which way the face looks here: a folded triangle's area cancels in the sum.
            let mine = net.face(i * 3);
            let mut way = [0.0; 3];
            for k in 0..3 { for f in ring(&net, i * 3 + k).0 { if !net.skin[f as usize / 3] && dot(net.face(f), mine).abs() > 0.9 { let a = area(&net, f); for e in 0..3 { way[e] += a[e] } } } }
            let l = dot(way, way).sqrt();
            if l < 1e-12 { continue }
            let way = way.map(|x| x / l);
            if dot(mine, way) > 0.0 { continue }
            let turned = (0..3).any(|k| {
                let h = i * 3 + k;
                if !cap(&net, h) { return false }
                let g = net.twin[h as usize];
                let (a, b, c, d) = (net.from(h), net.from(g), net.from(next(next(h))), net.from(next(next(g))));
                let (one, two) = ([c, d, b], [d, c, a]);
                if [one, two].iter().any(|q| dot(normal(net.p, *q), way) < 0.5 || shape(net.p, *q) < 1e-3) || net.reaches(next(next(h)), d) { return false }
                net.turn(h, one, two);
                true
            });
            if turned { done += 1; continue }
            'corner: for k in 0..3 {
                let h = i * 3 + k;
                let (fan, whole) = ring(&net, h);
                if !whole { continue }
                let v = net.from(h) as usize;
                let was = net.p[v];
                let rim: Vec<V3> = fan.iter().map(|k| net.p[net.from(next(*k)) as usize]).collect();
                let m = rim.len();
                let least = |net: &Net| fan.iter().map(|k| { let f = net.face(*k); shape(net.p, net.t[*k as usize / 3]) * dot(f, way).signum() }).fold(1.0, f64::min);
                let mut best = (least(&net).max(1e-3), was);
                let mid = [0, 1, 2].map(|e| rim.iter().map(|q| q[e]).sum::<f64>() / m as f64);
                let tries = std::iter::once(mid).chain((0..m).map(|j| [0, 1, 2].map(|e| (rim[j][e] + rim[(j + 1) % m][e] + 2.0 * mid[e]) / 4.0))).chain((0..m).map(|j| [0, 1, 2].map(|e| 0.7 * mid[e] + 0.3 * rim[j][e])));
                for to in tries.collect::<Vec<_>>() {
                    let Some(to) = truth.slide(to, was) else { continue };
                    net.p[v] = to;
                    let s = least(&net);
                    if s > best.0 { best = (s, to) }
                }
                net.p[v] = best.1;
                if best.1 != was { done += 1; break 'corner }
            }
        }
        if done == 0 { break }
    }
}

/// Whether every side is shared by just two triangles, running opposite ways.
pub fn closed(t: &[[u32; 3]]) -> bool {
    let twin = pair(t);
    let from = |h: u32| t[h as usize / 3][h as usize % 3];
    twin.iter().enumerate().all(|(h, g)| *g != NONE && from(h as u32) == from(next(*g)) && from(next(h as u32)) == from(*g))
}

/// Each side's partner in the neighbouring triangle; none where it isn't shared by just two.
fn pair(t: &[[u32; 3]]) -> Vec<u32> {
    let ends = |h: u32| { let x = t[h as usize / 3]; let (a, b) = (x[h as usize % 3], x[next(h) as usize % 3]); (a.min(b), a.max(b)) };
    // Sides sorted into a bin for their lower point; each bin is short.
    let points = t.iter().flatten().max().map_or(0, |m| *m as usize + 1);
    let mut start = vec![0u32; points + 1];
    let all = t.len() as u32 * 3;
    for h in 0..all { start[ends(h).0 as usize + 1] += 1 }
    for i in 0..points { start[i + 1] += start[i] }
    let mut fill = start.clone();
    let mut bin = vec![(0u32, 0u32); all as usize];
    for h in 0..all { let (a, b) = ends(h); let f = &mut fill[a as usize]; bin[*f as usize] = (b, h); *f += 1 }
    let mut twin = vec![NONE; all as usize];
    for w in start.windows(2) {
        let bin = &mut bin[w[0] as usize..w[1] as usize];
        bin.sort_unstable();
        for c in bin.chunk_by(|x, y| x.0 == y.0) { if let [x, y] = c { twin[x.1 as usize] = y.1; twin[y.1 as usize] = x.1 } }
    }
    twin
}

/// Reshapes the triangles of the cut faces so none is needlessly thin: where two lie in one face,
/// the side between them goes to whichever diagonal makes the rounder pair, and points inside a
/// face `slide` away from its edge. The edges themselves don't move.
fn even(p: &mut [V3], t: &mut [[u32; 3]], skin: &[bool], truth: &impl Truth) {
    let twin = pair(t);
    let mut net = Net { p, t, twin, skin };
    let cap = |net: &Net, h: u32| { let g = net.twin[h as usize]; g != NONE && !net.skin[h as usize / 3] && !net.skin[g as usize / 3] };
    let mut look: Vec<u32> = (0..net.twin.len() as u32).filter(|h| cap(&net, *h) && *h < net.twin[*h as usize]).collect();
    rounder(&mut net, &cap, look.clone());
    let mut seen = vec![false; net.p.len()];
    let mut moved = Vec::new();
    for h in 0..net.twin.len() as u32 {
        let v = net.from(h) as usize;
        if net.skin[h as usize / 3] || seen[v] || shape(net.p, net.t[h as usize / 3]) > 0.12 { continue }
        seen[v] = true;
        // The triangles round it must all lie in one face.
        let (mut fan, mut k) = (Vec::with_capacity(8), h);
        let whole = loop {
            if !cap(&net, k) || net.bend(k) < 0.9995 || fan.len() > 32 { break false }
            fan.push(k);
            k = net.twin[next(next(k)) as usize];
            if k == NONE { break false }
            if k == h { break true }
        };
        if !whole { continue }
        let was = net.p[v];
        let thin = |net: &Net| fan.iter().map(|k| shape(net.p, net.t[*k as usize / 3])).fold(1.0, f64::min);
        let (old, n) = (thin(&net), net.face(h));
        let mut mid = [0.0; 3];
        for k in &fan { let q = net.p[net.from(next(*k)) as usize]; for i in 0..3 { mid[i] += q[i] / fan.len() as f64 } }
        for step in [1.0, 0.6, 0.3] {
            let Some(to) = truth.slide([0, 1, 2].map(|i| was[i] + (mid[i] - was[i]) * step), was) else { break };
            net.p[v] = to;
            if thin(&net) > old && fan.iter().all(|k| dot(net.face(*k), n) > 0.99) { moved.extend(fan.iter().flat_map(|k| (0..3).map(move |j| k / 3 * 3 + j))); break }
            net.p[v] = was;
        }
    }
    look = moved;
    rounder(&mut net, &cap, look);
}
fn rounder(net: &mut Net, cap: &impl Fn(&Net, u32) -> bool, mut look: Vec<u32>) {
    let mut spare = look.len() * 8;
    while let Some(h) = look.pop() {
        if spare == 0 { break }
        spare -= 1;
        if !cap(net, h) || net.bend(h) < 0.9995 { continue }
        let g = net.twin[h as usize];
        let (a, b, c, d) = (net.from(h), net.from(g), net.from(next(next(h))), net.from(next(next(g))));
        let angle = |o: u32, net: &Net| {
            let (u, v) = (sub(net.p[a as usize], net.p[o as usize]), sub(net.p[b as usize], net.p[o as usize]));
            let n = cross(u, v);
            dot(n, n).sqrt().atan2(dot(u, v))
        };
        if angle(c, net) + angle(d, net) < std::f64::consts::PI + 1e-6 { continue }
        let old = net.face(h);
        let (one, two) = ([c, d, b], [d, c, a]);
        if [one, two].iter().any(|q| dot(normal(net.p, *q), old) < 0.99) || net.reaches(next(next(h)), d) { continue }
        net.turn(h, one, two);
        for e in [h, g] { for k in 0..3 { look.push(e / 3 * 3 + k) } }
    }
}

/// Splits the pattern's sides that cut a curve short by more than `stray`, each at the true
/// surface's point in between, until none do or `most` triangles is reached (the worst go first).
/// Both triangles at a side are split alike, so the mesh stays closed. /// Returns how far the surface still strays when `most` stopped it, else 0.
pub fn refine(p: &mut Vec<V3>, t: &mut Vec<[u32; 3]>, skin: &mut Vec<bool>, stray: f64, most: usize, truth: &impl Truth) -> f64 {
    let mut left = 0.0;
    // Triangles not yet known to be fine.
    let mut open = vec![true; t.len()];
    let mut caught = true;
    for round in 0..9 {
        // The cut faces need it once, and again where something got stuck.
        if caught { even(p, t, skin, truth) }
        let mut far: Vec<(f64, [u32; 2], V3)> = Vec::new();
        let twin = pair(t);
        for x in 0..twin.len() as u32 {
            let y = twin[x as usize];
            if y == NONE || y < x { continue }
            let (i, j) = (x as usize / 3, y as usize / 3);
            if !(skin[i] || skin[j]) || !(open[i] || open[j]) { continue }
            let (a, b) = (p[t[i][x as usize % 3] as usize], p[t[i][next(x) as usize % 3] as usize]);
            let d = sub(a, b);
            if dot(d, d) < 0.0064 { continue }
            let Some(m) = truth.middle(a, b, skin[i] != skin[j]) else { continue };
            let e = [0, 1, 2].map(|k| m[k] - (a[k] + b[k]) / 2.0);
            let e = dot(e, e).sqrt();
            if e > stray { far.push((e, [x, y], m)) }
        }
        if far.is_empty() { break }
        far.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let room = most.saturating_sub(t.len()) / 2;
        if round == 8 { break }
        if room < 100 { left = far[far.len() / 2].0; break }
        if far.len() > room { left = far[(room + far.len()) / 2].0; far.truncate(room) }
        let mut cut = vec![NONE; t.len() * 3];
        let base = p.len() as u32;
        for (k, f) in far.iter().enumerate() { for h in f.1 { cut[h as usize] = k as u32 } }
        let mut stuck = vec![false; t.len()];
        // A split that would fold a triangle over is left out, and its neighbours looked at again.
        let at = |p: &[V3], v: u32| if v >= base { far[(v - base) as usize].2 } else { p[v as usize] };
        let mut look: Vec<u32> = (0..t.len() as u32).filter(|i| cut[*i as usize * 3..][..3].iter().any(|c| *c != NONE)).collect();
        while let Some(i) = look.pop() {
            let i = i as usize;
            let c = [0, 1, 2].map(|k| cut[i * 3 + k]);
            if c == [NONE; 3] { continue }
            let n = normal(p, t[i]);
            let bad = split(t[i], c, base, |v| at(p, v)).iter().any(|q| {
                let [a, b, c] = q.map(|v| at(p, v));
                let m = cross(sub(b, a), sub(c, a));
                let l = dot(m, m).sqrt();
                // The pattern's surface is checked against the true one: the triangle may face a bit off itself.
                let n = if skin[i] { truth.facing([0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0), p[t[i][0] as usize]) } else { n };
                l < 1e-7 || dot(m, n) < 0.3 * l
            });
            if bad { stuck[i] = skin[i]; for k in c { if k != NONE { for h in far[k as usize].1 { cut[h as usize] = NONE; look.push(h / 3) } } } }
        }
        // Number the points that are really used.
        let mut name = vec![NONE; far.len()];
        for c in &cut { if *c != NONE && name[*c as usize] == NONE { name[*c as usize] = p.len() as u32; p.push(far[*c as usize].2) } }
        let (mut nt, mut ns, mut no) = (Vec::with_capacity(t.len() + 2 * far.len()), Vec::new(), Vec::new());
        let mut free = Vec::new();
        for i in 0..t.len() {
            let c = [0, 1, 2].map(|k| cut[i * 3 + k]);
            if stuck[i] { free.push(nt.len() as u32) }
            if c == [NONE; 3] { nt.push(t[i]); ns.push(skin[i]); no.push(stuck[i]); continue }
            let c = c.map(|k| if k == NONE { NONE } else { name[k as usize] });
            for q in split(t[i], c, 0, |v| p[v as usize]) { nt.push(q); ns.push(skin[i]); no.push(true) }
        }
        (*t, *skin, open) = (nt, ns, no);
        caught = !free.is_empty();
        if caught {
            loosen(p, t, skin, &free, &mut open, truth);
            if round >= 2 { force(p, t, skin, &free, &mut open, truth, stray) }
            if round >= 3 && round % 2 == 1 { merge(p, t, skin, &free, &mut open, truth, None) }
        }
    }
    left
}

/// Reshapes thin triangles of the pattern's surface that a cut face's edge couldn't be rounded
/// past, so the next try can: their long sides are turned, then the point facing the edge eased away.
fn loosen(p: &mut [V3], t: &mut [[u32; 3]], skin: &[bool], stuck: &[u32], open: &mut [bool], truth: &impl Truth) {
    let mut fixed = vec![false; p.len()];
    for (x, s) in t.iter().zip(skin) { if !s { for v in x { fixed[*v as usize] = true } } }
    let twin = pair(t);
    let mut net = Net { p, t, twin, skin };
    for i in stuck {
        for k in 0..3 {
            let h = i * 3 + k;
            if !net.inner(h) || net.bend(h) < 0.7 { continue }
            let g = net.twin[h as usize];
            let (a, b, c, d) = (net.from(h), net.from(g), net.from(next(next(h))), net.from(next(next(g))));
            let (one, two) = ([c, d, b], [d, c, a]);
            let was = shape(net.p, net.t[h as usize / 3]).min(shape(net.p, net.t[g as usize / 3]));
            let n = [net.face(h), net.face(g)];
            if shape(net.p, one).min(shape(net.p, two)) <= was || [one, two].iter().any(|q| n.iter().any(|n| dot(normal(net.p, *q), *n) < 0.6)) || net.reaches(next(next(h)), d) { continue }
            net.turn(h, one, two);
            (open[h as usize / 3], open[g as usize / 3]) = (true, true);
            break;
        }
        for k in 0..3 {
            let h = i * 3 + k;
            let v = net.from(h) as usize;
            if fixed[v] { continue }
            let (mut fan, mut k) = (Vec::with_capacity(8), h);
            let whole = loop { fan.push(k); k = net.twin[next(next(k)) as usize]; if k == NONE || fan.len() > 32 { break false } if k == h { break true } };
            if !whole { continue }
            let was = net.p[v];
            let mut mid = [0.0; 3];
            for k in &fan { let q = net.p[net.from(next(*k)) as usize]; for i in 0..3 { mid[i] += q[i] / fan.len() as f64 } }
            let thin = |net: &Net| fan.iter().map(|k| shape(net.p, net.t[*k as usize / 3])).fold(1.0, f64::min);
            let (old, faces) = (thin(&net), fan.iter().map(|k| net.face(*k)).collect::<Vec<_>>());
            for step in [1.0, 0.6, 0.3] {
                // The middle of a side from the point to its mirror image past `to` is `to` itself, put on the surface.
                let to = [0, 1, 2].map(|i| was[i] + (mid[i] - was[i]) * step);
                let Some(to) = truth.middle(was, [0, 1, 2].map(|i| 2.0 * to[i] - was[i]), false) else { continue };
                net.p[v] = to;
                if thin(&net) > old && fan.iter().zip(&faces).all(|(k, n)| dot(net.face(*k), *n) > 0.6) { for k in &fan { open[*k as usize / 3] = true } break }
                net.p[v] = was;
            }
        }
    }
}

/// Where rounding a side would push past the triangle's far point: splits the side and turns the
/// folded half over into its neighbour in one go. Triangles keep their places; new ones go last.
fn force(p: &mut Vec<V3>, t: &mut Vec<[u32; 3]>, skin: &mut Vec<bool>, stuck: &[u32], open: &mut Vec<bool>, truth: &impl Truth, stray: f64) {
    let twin = pair(t);
    let mut used = vec![false; t.len()];
    for i in stuck { for k in 0..3 {
        let h = i * 3 + k;
        let g = twin[h as usize];
        if g == NONE || skin[g as usize / 3] == skin[*i as usize] { continue }
        let (i, j) = (*i as usize, g as usize / 3);
        let (a, b, c) = (t[i][k as usize], t[i][(k as usize + 1) % 3], t[i][(k as usize + 2) % 3]);
        let (pa, pb) = (p[a as usize], p[b as usize]);
        let Some(m) = truth.middle(pa, pb, true) else { continue };
        let e = [0, 1, 2].map(|k| m[k] - (pa[k] + pb[k]) / 2.0);
        if dot(e, e).sqrt() <= stray { continue }
        let far = t[j][(g as usize % 3 + 2) % 3];
        let name = p.len() as u32;
        let at = |v: u32| if v == name { m } else { p[v as usize] };
        let sound = |q: [u32; 3], s: bool, was: V3| {
            let [x, y, z] = q.map(at);
            let n = cross(sub(y, x), sub(z, x));
            let l = dot(n, n).sqrt();
            let want = if s { truth.facing([0, 1, 2].map(|k| (x[k] + y[k] + z[k]) / 3.0), pa) } else { was };
            l > 1e-7 && dot(n, want) > 0.3 * l
        };
        let cap = normal(p, t[j]);
        // b-a on the cut face's side.
        let (c1, c2) = ([b, name, far], [name, a, far]);
        if !sound(c1, skin[j], cap) || !sound(c2, skin[j], cap) { continue }
        // The folded half is at `a` or at `b`; its outer side joins the neighbour there.
        for (good, side, at_a) in [([name, b, c], h / 3 * 3 + (k + 2) % 3, true), ([a, name, c], h / 3 * 3 + (k + 1) % 3, false)] {
            let o = twin[side as usize];
            if o == NONE || !skin[o as usize / 3] { continue }
            let n = o as usize / 3;
            if n == j || used[i] || used[j] || used[n] { continue }
            let d = t[n][(o as usize % 3 + 2) % 3];
            let (one, two) = if at_a { ([a, name, d], [name, c, d]) } else { ([name, b, d], [c, name, d]) };
            let flat = normal(p, t[i]);
            if ![good, one, two].iter().all(|q| sound(*q, true, flat)) { continue }
            for x in [i, j, n] { used[x] = true; for e in 0..3 { let g = twin[x * 3 + e]; if g != NONE { used[g as usize / 3] = true } } }
            p.push(m);
            (t[i], t[n], t[j]) = (good, one, c1);
            t.extend([two, c2]);
            skin.extend([true, skin[j]]);
            for x in [i, j, n] { open[x] = true }
            open.extend([true, true]);
            break;
        }
        break;
    } }
}

/// What `loosen` can't free: the point in the way is merged into one of its neighbours.
fn merge(p: &[V3], t: &mut Vec<[u32; 3]>, skin: &mut Vec<bool>, stuck: &[u32], open: &mut Vec<bool>, truth: &impl Truth, strict: Option<f64>) {
    let mut fixed = vec![false; p.len()];
    for (x, s) in t.iter().zip(skin.iter()) { if !s { for v in x { fixed[*v as usize] = true } } }
    let twin = pair(t);
    let mut used = vec![false; t.len()];
    let mut gone = vec![false; t.len()];
    // Points whose surroundings this pass has changed already.
    let mut busy = vec![false; p.len()];
    for i in stuck { 'corner: for k in 0..3 {
        let h = i * 3 + k;
        let v = t[*i as usize][k as usize];
        if fixed[v as usize] { continue }
        let (mut fan, mut e) = (Vec::with_capacity(8), h);
        let whole = loop { fan.push(e / 3); e = twin[next(next(e)) as usize]; if e == NONE || fan.len() > 32 { break false } if e == h { break true } };
        if !whole || fan.iter().any(|f| used[*f as usize]) { continue }
        let mut into = vec![t[*i as usize][(k as usize + 1) % 3], t[*i as usize][(k as usize + 2) % 3]];
        if strict.is_some() { for f in &fan { for q in t[*f as usize] { if q != v && !into.contains(&q) { into.push(q) } } } }
        for w in into {
            let round: Vec<u32> = fan.iter().map(|f| { let x = t[*f as usize]; x[(x.iter().position(|q| *q == v).unwrap() + 1) % 3] }).collect();
            let m = round.len();
            if busy[v as usize] || round.iter().any(|q| busy[*q as usize]) { continue 'corner }
            let Some(at) = round.iter().position(|q| *q == w) else { continue };
            // `w` may not already join another point round `v`, beyond its two neighbours there.
            let beside = [round[(at + 1) % m], round[(at + m - 1) % m]];
            let by = *fan.iter().find(|f| t[**f as usize].contains(&w)).unwrap();
            let mut e = by * 3 + t[by as usize].iter().position(|q| *q == w).unwrap() as u32;
            let start = e;
            let mut clash = false;
            for step in 0.. {
                let x = t[e as usize / 3];
                clash |= step > 64 || x.iter().any(|q| round.contains(q) && *q != w && !beside.contains(q));
                e = twin[next(next(e)) as usize];
                if e == NONE { clash = true }
                if clash || e == start { break }
            }
            // How badly the worst of the triangles here faces now.
            let now = if strict.is_none() { 1.0 } else { fan.iter().map(|f| {
                let [a, b, c] = t[*f as usize].map(|q| p[q as usize]);
                dot(normal(p, t[*f as usize]), truth.facing([0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0), p[v as usize]))
            }).fold(1.0, f64::min) };
            let sound = |f: &u32| {
                let x = t[*f as usize];
                if x.contains(&w) { return true }
                let q = x.map(|q| if q == v { w } else { q });
                let [a, b, c] = q.map(|q| p[q as usize]);
                let n = truth.facing([0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0), p[v as usize]);
                // `strict`: how far the surface may stray once a point is gone.
                let near = |stray: f64| [(a, b), (b, c), (c, a)].into_iter().all(|(x, y)| {
                    let Some(m) = truth.middle(x, y, false) else { return true };
                    let e = [0, 1, 2].map(|k| m[k] - (x[k] + y[k]) / 2.0);
                    dot(e, e).sqrt() <= stray
                });
                match strict { Some(s) => shape(p, q) > 0.02 && dot(normal(p, q), n) > (now + 0.02).clamp(0.7, 0.92) && near(s), None => shape(p, q) > 0.02 && dot(normal(p, q), n) > 0.5 }
            };
            if clash || !fan.iter().all(sound) { continue }
            // Neighbours of the triangles that go must be left for another time, so nothing is joined twice.
            for f in &fan {
                let f = *f as usize;
                used[f] = true;
                for e in 0..3 { let g = twin[f * 3 + e]; if g != NONE { used[g as usize / 3] = true } }
                if t[f].contains(&w) { gone[f] = true } else { t[f] = t[f].map(|q| if q == v { w } else { q }) }
                open[f] = true;
            }
            for q in &round { busy[*q as usize] = true }
            busy[v as usize] = true;
            break 'corner;
        }
    } }
    let mut keep = gone.iter().map(|g| !g);
    t.retain(|_| keep.next().unwrap());
    let mut keep = gone.iter().map(|g| !g);
    skin.retain(|_| keep.next().unwrap());
    let mut keep = gone.iter().map(|g| !g);
    open.retain(|_| keep.next().unwrap());
}

/// A triangle cut at the points `c` on its sides (numbered from `base`).
fn split(t: [u32; 3], c: [u32; 3], base: u32, at: impl Fn(u32) -> V3) -> Vec<[u32; 3]> {
    let has = c.map(|x| x != NONE);
    let m = [0, 1, 2].map(|k| if has[k] { base + c[k] } else { NONE });
    match has.iter().filter(|x| **x).count() {
        1 => { let k = has.iter().position(|x| *x).unwrap(); vec![[t[k], m[k], t[(k + 2) % 3]], [m[k], t[(k + 1) % 3], t[(k + 2) % 3]]] }
        2 => {
            // Corner `b` lies between the two cut sides; the rest is a quad, split the shorter way.
            let k = has.iter().position(|x| !*x).unwrap();
            let (a, b, d) = (t[(k + 1) % 3], t[(k + 2) % 3], t[k]);
            let (x, y) = (m[(k + 1) % 3], m[(k + 2) % 3]);
            let long = |u: u32, v: u32| { let e = sub(at(u), at(v)); dot(e, e) };
            if long(a, y) < long(d, x) { vec![[x, b, y], [a, x, y], [a, y, d]] } else { vec![[x, b, y], [a, x, d], [x, y, d]] }
        }
        3 => vec![[t[0], m[0], m[2]], [m[0], t[1], m[1]], [m[1], t[2], m[2]], [m[0], m[1], m[2]]],
        _ => vec![t],
    }
}
