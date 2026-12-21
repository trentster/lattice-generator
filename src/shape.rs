//! Recognises the picked body from SolidCraft's face list (`model.faces`, world coordinates).
use crate::mesher::{Solid, V3, cross, dot};
use crate::sheet::Floor;
use serde_json::Value;
use std::f64::consts::PI;

/// The body and where it stands: `origin` is the middle of its bottom, `axes` its own X, Y, Z.
/// A hollow body with a floor is the part round the hollow, with the floor beyond its bottom or top.
#[derive(Clone, Debug)]
pub struct Found { pub solid: Solid, pub floor: [Option<Floor>; 2], pub origin: V3, pub axes: [V3; 3] }

impl Found {
    pub fn world(&self, p: V3) -> V3 {
        let mut o = self.origin;
        for k in 0..3 { for i in 0..3 { o[k] += p[i] * self.axes[i][k] } }
        o
    }
    /// A solid shape lying flat, no more than a third as tall as it is wide: a plate, a tile or a disc.
    /// Its top and bottom are where the lattice shows, so they get no solid layer.
    pub fn plate(&self) -> bool {
        match self.solid {
            Solid::Block { x, y, height } => 3.0 * height <= x.min(y),
            Solid::Rod { r, height } => 3.0 * height <= 2.0 * r,
            Solid::Cone { r, height } => 3.0 * height <= 2.0 * r[0].min(r[1]),
            _ => false,
        }
    }
    /// Open at both ends, or not hollow at all?
    pub fn hollow(&self) -> bool { matches!(self.solid, Solid::Pipe { .. } | Solid::Cup { .. } | Solid::Tube { .. }) }
    /// "Pipe Ø120 × 150 mm, 8 mm wall"
    pub fn describe(&self) -> String {
        let tall = mm(self.solid.height() + self.floor.iter().flatten().map(|f| f.thick).sum::<f64>());
        let floored = self.floor.iter().any(Option::is_some);
        // A wall's thickness, or its range when it varies.
        let wall = |a: f64, b: f64| if mm(a) == mm(b) { format!("{} mm wall", mm(a)) } else { format!("{}–{} mm wall", mm(a.min(b)), mm(a.max(b))) };
        match self.solid {
            Solid::Block { x, y, .. } => format!("Block {} × {} × {tall} mm", mm(x), mm(y)),
            Solid::Pipe { r_in, r_out, .. } => format!("{} Ø{} × {tall} mm, {} mm wall", if floored { "Pot" } else { "Pipe" }, mm(2.0 * r_out), mm(r_out - r_in)),
            Solid::Rod { r, .. } => format!("Cylinder Ø{} × {tall} mm", mm(2.0 * r)),
            Solid::Cup { inner, outer, height } => {
                // Square to the wall, as it was modelled.
                let l = height / (outer[1] - outer[0]).hypot(height);
                let ends = [0, 1].map(|k| mm(2.0 * self.floor[k].map_or(outer[k], |f| f.radius)));
                format!("{} Ø{}–{} × {tall} mm, {}", if floored { "Tapered pot" } else { "Tapered pipe" }, ends[0], ends[1], wall((outer[0] - inner[0]) * l, (outer[1] - inner[1]) * l))
            }
            Solid::Cone { r, .. } => format!("Cone Ø{}–{} × {tall} mm", mm(2.0 * r[0]), mm(2.0 * r[1])),
            Solid::Tube { x, y, inner: [x0, x1, y0, y1], .. } => {
                let walls = [x0 + x / 2.0, x / 2.0 - x1, y0 + y / 2.0, y / 2.0 - y1];
                let (lo, hi) = (walls.iter().cloned().fold(f64::MAX, f64::min), walls.iter().cloned().fold(0.0, f64::max));
                format!("{} {} × {} × {tall} mm, {}", if floored { "Open box" } else { "Hollow box" }, mm(x), mm(y), wall(lo, hi))
            }
        }
    }
}

/// The most a note in the form holds without wrapping: SolidCraft draws it across the whole form.
pub const LINE: usize = 38;

impl Found {
    /// `describe` on one line of the form: rounder numbers, then without the wall, if need be.
    /// The Ready panel's rows for the shape: what it is, then its wall, each short enough for a narrow panel.
    pub fn rows(&self) -> Vec<String> {
        let full = self.describe();
        let short = if full.chars().count() <= LINE { full } else { rounded(&full) };
        short.split(", ").map(String::from).collect()
    }
    pub fn note(&self) -> String {
        let full = self.describe();
        if full.chars().count() <= LINE { return full }
        let mut short = rounded(&full);
        if short.chars().count() > LINE && let Some(i) = short.find(", ") { short.truncate(i) }
        short
    }
}

/// Rounder numbers: 195.66 becomes 196 and 16.32 becomes 16.3.
fn rounded(full: &str) -> String {
    let mut short = String::new();
    let mut number = String::new();
    for c in full.chars().chain(std::iter::once('\n')) {
        if c.is_ascii_digit() || c == '.' { number.push(c); continue }
        if let Ok(x) = number.parse::<f64>() { let k = if x >= 100.0 { 1.0 } else { 10.0 }; short += &mm((x * k).round() / k) }
        number.clear();
        if c != '\n' { short.push(c) }
    }
    short
}

/// Why a body can't be used, on one line of the form. Build gives the whole reason.
pub fn brief(why: &str) -> &'static str {
    let has = |w: &str| why.contains(w);
    if has("rounded edges") { "Can't use: rounded edges or holes" }
    else if has("curved faces") { "Can't use: it has curved faces" }
    else if has("point") { "Can't use: it comes to a point" }
    else if has("steps") { "Can't use: steps or sloping ends" }
    else if has("cut or a hole") { "Can't use: it has a cut or a hole" }
    else { "Can't use this shape" }
}

/// A length without needless decimals: 120, 18.2, 0.85.
pub fn mm(x: f64) -> String {
    let s = format!("{x:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn unit(a: V3) -> V3 { let l = dot(a, a).sqrt(); a.map(|c| c / l) }
fn v3(v: &Value) -> Option<V3> { let a = v.as_array()?; Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?]) }
fn near(a: f64, b: f64) -> bool { (a - b).abs() <= 0.005 * a.abs().max(b.abs()) }

/// Follows every reason a shape can't be used: what does work.
const ONLY: &str = "Lattice works on plain blocks, boxes, pots, pipes, cylinders and cones with flat ends.";
/// What's wrong, then what works.
fn cannot(why: &str) -> String { format!("{why} {ONLY}") }

/// A round face: a point on its axis, the axis, and its area. `taper` is a cone's tip and the
/// tangent of its half-angle; otherwise `radius` holds everywhere.
struct Round { on: V3, axis: V3, radius: f64, taper: Option<f64>, area: f64 }

/// What the body is, or why it can't be used, in the user's words.
pub fn find(faces: &Value) -> Result<Found, String> {
    let list = faces["faces"].as_array().ok_or("SolidCraft gave no faces for this shape. Pick it again.")?;
    let (mut planes, mut rounds) = (Vec::new(), Vec::new());
    for f in list {
        let area = f["area"].as_f64().unwrap_or(0.0);
        match f["surface_type"].as_str().unwrap_or("") {
            "plane" => {
                let (Some(n), Some(p)) = (v3(&f["plane_normal"]), v3(&f["point"]).or_else(|| v3(&f["centroid"]))) else { return Err(cannot("SolidCraft didn't say what shape this is.")) };
                planes.push((unit(n), p, area));
            }
            "cylinder" => {
                let c = &f["cylinder"];
                let (Some(o), Some(a), Some(r)) = (v3(&c["origin"]), v3(&c["axis"]), c["radius"].as_f64()) else { return Err(cannot("SolidCraft didn't say what shape this is.")) };
                rounds.push(Round { on: o, axis: unit(a), radius: r, taper: None, area });
            }
            "cone" => {
                let c = &f["cone"];
                let (Some(o), Some(a), Some(h)) = (v3(&c["apex"]), v3(&c["axis"]), c["half_angle_deg"].as_f64()) else { return Err(cannot("SolidCraft didn't say what shape this is.")) };
                rounds.push(Round { on: o, axis: unit(a), radius: 0.0, taper: Some(h.abs().to_radians().tan()), area });
            }
            _ => return Err(cannot("This shape has curved faces Lattice can't follow.")),
        }
    }
    if rounds.is_empty() { block(&planes) } else { round(&planes, &rounds) }
}

/// The flat faces lying one way: the direction, and each face's place along it, whether it faces
/// along (true) or against it, and its area; in order.
struct Way { along: V3, faces: Vec<(f64, bool, f64)> }
impl Way {
    fn facing(&self) -> Vec<bool> { self.faces.iter().map(|f| f.1).collect() }
    fn flip(&mut self) {
        self.along = self.along.map(|c| -c);
        for f in &mut self.faces { *f = (-f.0, !f.1, f.2) }
        self.faces.reverse();
    }
}

fn block(planes: &[(V3, V3, f64)]) -> Result<Found, String> {
    let no = || cannot(&format!("This shape has {} flat faces, so it isn't a plain block or box.", planes.len()));
    let holed = || cannot("This shape has a cut or a hole in a face.");
    let mut ways: Vec<Way> = Vec::new();
    for (n, p, area) in planes {
        let up = n.iter().find(|c| c.abs() > 0.5).is_none_or(|c| *c > 0.0);
        let at = ways.iter().position(|w| dot(w.along, *n).abs() > 0.9999).unwrap_or_else(|| { ways.push(Way { along: if up { *n } else { n.map(|c| -c) }, faces: vec![] }); ways.len() - 1 });
        let along = ways[at].along;
        ways[at].faces.push((dot(*p, along), dot(*n, along) > 0.0, *area));
    }
    if ways.len() != 3 || [(0, 1), (1, 2), (0, 2)].iter().any(|(a, b)| dot(ways[*a].along, ways[*b].along).abs() > 1e-4) { return Err(no()) }
    for w in &mut ways { w.faces.sort_by(|a, b| a.0.total_cmp(&b.0)) }
    let steepest = |ways: &[Way], axis: usize| (0..ways.len()).max_by(|a, b| ways[*a].along[axis].abs().total_cmp(&ways[*b].along[axis].abs())).unwrap();
    // A plain block stands on its steepest way; a box on the one its hollow runs.
    let solid = ways.iter().all(|w| w.faces.len() == 2);
    let up = if solid { steepest(&ways, 2) } else {
        let short: Vec<usize> = (0..3).filter(|k| ways[*k].faces.len() != 4).collect();
        if short.len() != 1 { return Err(no()) }
        short[0]
    };
    let mut w = ways.remove(up);
    if w.along[2] < -1e-6 { w.flip() }
    let mut u = ways.remove(steepest(&ways, 0));
    if u.along[0] < -1e-6 { u.flip() }
    let mut v = ways.remove(0);
    let side = cross(w.along, u.along);
    if dot(side, v.along) < 0.0 { v.flip() }
    let place = |z: f64| { let mut o = [0.0; 3]; for k in 0..3 { o[k] = w.along[k] * z + u.along[k] * (u.faces[0].0 + u.faces[u.faces.len() - 1].0) / 2.0 + v.along[k] * (v.faces[0].0 + v.faces[v.faces.len() - 1].0) / 2.0 } o };
    let long = |w: &Way| w.faces[w.faces.len() - 1].0 - w.faces[0].0;
    let (x, y, tall) = (long(&u), long(&v), long(&w));
    let axes = [u.along, side, w.along];
    if solid {
        if [&u, &v, &w].iter().any(|w| w.facing() != [false, true]) { return Err(no()) }
        if [(&u, y * tall), (&v, x * tall), (&w, x * y)].iter().any(|(w, a)| w.faces.iter().any(|f| !near(f.2, *a))) { return Err(holed()) }
        return Ok(Found { solid: Solid::Block { x, y, height: tall }, floor: [None; 2], origin: place(w.faces[0].0), axes });
    }
    // Each side: outside, hollow, hollow, outside. Up: both ends, and the hollow's floor if it has one.
    if [&u, &v].iter().any(|w| w.facing() != [false, true, false, true]) { return Err(no()) }
    let (z0, z1, at) = match w.facing()[..] {
        [false, true] => (w.faces[0].0, w.faces[1].0, None),
        [false, true, true] => (w.faces[1].0, w.faces[2].0, Some(0)),
        [false, false, true] => (w.faces[0].0, w.faces[1].0, Some(1)),
        _ => return Err(no()),
    };
    let (dx, dy) = (u.faces[2].0 - u.faces[1].0, v.faces[2].0 - v.faces[1].0);
    let height = z1 - z0;
    let ends = |k: usize| if at == Some(k) { x * y } else { x * y - dx * dy };
    let mut right = [(&u, y, dy), (&v, x, dx)].iter().all(|(w, out, within)| w.faces.iter().enumerate().all(|(i, f)| near(f.2, if i == 0 || i == 3 { out * tall } else { within * height })));
    right &= near(w.faces[0].2, ends(0)) && near(w.faces[w.faces.len() - 1].2, ends(1)) && (at.is_none() || near(w.faces[1].2, dx * dy));
    if !right { return Err(holed()) }
    let (mx, my) = ((u.faces[0].0 + u.faces[3].0) / 2.0, (v.faces[0].0 + v.faces[3].0) / 2.0);
    let mut floor = [None; 2];
    if let Some(k) = at { floor[k] = Some(Floor { thick: tall - height, radius: 0.0 }) }
    let inner = [u.faces[1].0 - mx, u.faces[2].0 - mx, v.faces[1].0 - my, v.faces[2].0 - my];
    Ok(Found { solid: Solid::Tube { x, y, inner, height }, floor, origin: place(z0), axes })
}

fn round(planes: &[(V3, V3, f64)], rounds: &[Round]) -> Result<Found, String> {
    let (o, a) = (rounds[0].on, rounds[0].axis);
    let axis = if a.iter().rev().find(|c| c.abs() > 1e-6).is_none_or(|c| *c > 0.0) { a } else { a.map(|c| -c) };
    let stepped = || cannot("This shape has steps, cuts or sloping ends.");
    for f in rounds {
        let d = [f.on[0] - o[0], f.on[1] - o[1], f.on[2] - o[2]];
        let off = { let t = dot(d, axis); dot(d, d) - t * t };
        if dot(f.axis, axis).abs() < 0.99999 || off > 1e-4 { return Err(cannot("This shape has rounded edges or holes.")) }
    }
    if planes.len() == 1 && rounds.iter().any(|f| f.taper.is_some()) { return Err("This cone comes to a point. Cut the pointed tip off flat and it will work.".into()) }
    if !(2..=3).contains(&planes.len()) || planes.iter().any(|p| dot(p.0, axis).abs() < 0.9999) { return Err(stepped()) }
    let mut flats: Vec<(f64, bool, f64)> = planes.iter().map(|p| (dot(p.1, axis), dot(p.0, axis) > 0.0, p.2)).collect();
    flats.sort_by(|a, b| a.0.total_cmp(&b.0));
    // The whole body, and the part its hollow takes: all of it, or less a floor.
    let last = flats.len() - 1;
    let (low, high) = (flats[0].0, flats[last].0);
    let (z0, z1, at) = match flats.iter().map(|f| f.1).collect::<Vec<_>>()[..] {
        [_, _] => (low, high, None),
        [_, true, _] => (flats[1].0, high, Some(0)),
        [_, false, _] => (low, flats[1].0, Some(1)),
        _ => return Err(stepped()),
    };
    let middle = (z0 + z1) / 2.0;
    // Each wall as a straight line: its radius at height 0 along the axis, and its growth per mm.
    // A round face can come in two halves.
    let mut walls: Vec<([f64; 2], f64)> = Vec::new();
    let radius = |w: &[f64; 2], z: f64| w[0] + w[1] * z;
    for f in rounds {
        let line = match f.taper {
            None => [f.radius, 0.0],
            Some(t) => { let tip = dot(f.on, axis); let t = if middle > tip { t } else { -t }; [-tip * t, t] }
        };
        match walls.iter_mut().find(|w| [z0, z1].iter().all(|z| (radius(&w.0, *z) - radius(&line, *z)).abs() < 1e-3)) { Some(w) => w.1 += f.area, None => walls.push((line, f.area)) }
    }
    walls.sort_by(|a, b| radius(&a.0, middle).total_cmp(&radius(&b.0, middle)));
    if walls.len() > 2 || (at.is_some() && walls.len() != 2) { return Err(stepped()) }
    let hollow = walls.len() == 2;
    let (out, within) = (walls[walls.len() - 1], walls[0]);
    let slant = |w: &[f64; 2], a: f64, b: f64| PI * (radius(w, a) + radius(w, b)) * (radius(w, b) - radius(w, a)).hypot(b - a);
    if radius(&out.0, low) < 1e-6 || radius(&out.0, high) < 1e-6 { return Err(cannot("This cone is pinched to a point.")) }
    if hollow && [z0, z1].iter().any(|z| radius(&within.0, *z) < 0.05) { return Err(cannot("The hollow in this shape narrows to a point.")) }
    if hollow && [z0, z1].iter().any(|z| radius(&out.0, *z) - radius(&within.0, *z) < 0.05) { return Err(cannot("This shape's wall runs out to nothing.")) }
    let disc = |w: &[f64; 2], z: f64| PI * radius(w, z).powi(2);
    let end = |k: usize, z: f64| disc(&out.0, z) - if hollow && at != Some(k) { disc(&within.0, z) } else { 0.0 };
    let mut right = near(out.1, slant(&out.0, low, high)) && near(flats[0].2, end(0, low)) && near(flats[last].2, end(1, high));
    if hollow { right &= near(within.1, slant(&within.0, z0, z1)) }
    if let Some(k) = at { right &= near(flats[1].2, disc(&within.0, if k == 0 { z0 } else { z1 })) }
    if !right { return Err(cannot("This shape isn't a full round, or has a cut or a hole in it.")) }
    let t = dot(o, axis);
    let origin = [0, 1, 2].map(|k| o[k] + axis[k] * (z0 - t));
    let hint = if axis[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let m = dot(hint, axis);
    let u = unit([0, 1, 2].map(|k| hint[k] - m * axis[k]));
    let height = z1 - z0;
    let ends = |w: &[f64; 2]| [radius(w, z0), radius(w, z1)];
    let (outer, inner) = (ends(&out.0), ends(&within.0));
    let straight = |r: [f64; 2]| (r[0] - r[1]).abs() < 1e-6;
    let solid = match (hollow, straight(outer) && straight(inner)) {
        (true, true) => Solid::Pipe { r_in: inner[0], r_out: outer[0], height },
        (true, false) => Solid::Cup { inner, outer, height },
        (false, true) => Solid::Rod { r: outer[0], height },
        (false, false) => Solid::Cone { r: outer, height },
    };
    let mut floor = [None; 2];
    if let Some(k) = at { floor[k] = Some(Floor { thick: high - low - height, radius: radius(&out.0, if k == 0 { low } else { high }) }) }
    Ok(Found { solid, floor, origin, axes: [u, cross(axis, u), axis] })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::f64::consts::TAU;
    use serde_json::json;
    fn plane(n: V3, p: V3, area: f64) -> Value { json!({"surface_type": "plane", "plane_normal": n, "point": p, "area": area}) }
    fn wall(o: V3, a: V3, r: f64, area: f64) -> Value { json!({"surface_type": "cylinder", "plane_normal": null, "point": [0, 0, 0], "area": area, "cylinder": {"origin": o, "axis": a, "radius": r}}) }
    pub fn box_faces() -> Value {
        json!({"faces": [plane([0.0, 0.0, -1.0], [12.0, 3.0, 5.0], 1200.0), plane([0.0, 0.0, 1.0], [11.0, 4.0, 55.0], 1200.0), plane([1.0, 0.0, 0.0], [50.0, 1.0, 9.0], 1500.0),
            plane([-1.0, 0.0, 0.0], [10.0, 1.0, 9.0], 1500.0), plane([0.0, 1.0, 0.0], [20.0, 15.0, 9.0], 2000.0), plane([0.0, -1.0, 0.0], [20.0, -15.0, 9.0], 2000.0)]})
    }
    #[test]
    fn a_block_anywhere() {
        let f = find(&box_faces()).unwrap();
        assert_eq!(f.solid, Solid::Block { x: 40.0, y: 30.0, height: 50.0 });
        assert_eq!(f.origin, [30.0, 0.0, 5.0]);
        assert_eq!(f.world([20.0, 15.0, 50.0]), [50.0, 15.0, 55.0]);
        assert_eq!(f.describe(), "Block 40 × 30 × 50 mm");
    }
    #[test]
    fn a_tilted_block_keeps_its_size_and_is_right_handed() {
        let (s, c) = 0.5f64.sin_cos();
        let turn = |p: V3| [p[0] * c - p[2] * s, p[1], p[0] * s + p[2] * c];
        let mut v = box_faces();
        for f in v["faces"].as_array_mut().unwrap() { for k in ["plane_normal", "point"] { let p = v3(&f[k]).unwrap(); f[k] = json!(turn(p)) } }
        let f = find(&v).unwrap();
        let Solid::Block { x, y, height } = f.solid else { panic!() };
        assert!((x - 40.0).abs() < 1e-9 && (y - 30.0).abs() < 1e-9 && (height - 50.0).abs() < 1e-9);
        assert!((dot(cross(f.axes[0], f.axes[1]), f.axes[2]) - 1.0).abs() < 1e-9);
        let (got, want) = (f.world([20.0, 15.0, 50.0]), turn([50.0, 15.0, 55.0]));
        for k in 0..3 { assert!((got[k] - want[k]).abs() < 1e-9) }
    }
    #[test]
    fn pipes_and_rods() {
        let end = |r: f64, i: f64| PI * (r * r - i * i);
        let (z, d) = ([0.0, 0.0, 1.0], [0.0, 0.0, -1.0]);
        let o = [5.0, 6.0, 99.0];
        let v = json!({"faces": [plane(z, [60.0, 6.0, 150.0], end(60.0, 52.0)), plane(d, [60.0, 6.0, 0.0], end(60.0, 52.0)), wall(o, z, 60.0, TAU * 60.0 * 150.0), wall(o, d, 52.0, TAU * 52.0 * 75.0), wall(o, d, 52.0, TAU * 52.0 * 75.0)]});
        let f = find(&v).unwrap();
        assert_eq!((f.solid, f.origin), (Solid::Pipe { r_in: 52.0, r_out: 60.0, height: 150.0 }, [5.0, 6.0, 0.0]));
        assert_eq!(f.describe(), "Pipe Ø120 × 150 mm, 8 mm wall");
        let x = [1.0, 0.0, 0.0];
        let v = json!({"faces": [plane(x, [40.0, 0.0, 0.0], end(25.0, 0.0)), plane([-1.0, 0.0, 0.0], [0.0; 3], end(25.0, 0.0)), wall([9.0, 0.0, 0.0], x, 25.0, TAU * 25.0 * 40.0)]});
        assert_eq!(find(&v).unwrap().solid, Solid::Rod { r: 25.0, height: 40.0 });
    }
    #[test]
    fn other_bodies_are_refused_in_plain_words() {
        let mut holed = box_faces();
        holed["faces"][0]["area"] = json!(1100.0);
        holed["faces"][1]["area"] = json!(1100.0);
        assert!(find(&holed).unwrap_err().contains("hole in a face"));
        let mut drilled = box_faces();
        drilled["faces"].as_array_mut().unwrap().push(wall([0.0; 3], [0.0, 0.0, 1.0], 3.0, 900.0));
        assert!(find(&drilled).is_err());
    }
    fn cone(apex: V3, axis: V3, tan: f64, area: f64) -> Value { json!({"surface_type": "cone", "plane_normal": null, "point": [0, 0, 0], "area": area, "cone": {"apex": apex, "axis": axis, "half_angle_deg": tan.atan().to_degrees()}}) }
    #[test]
    fn cones_and_tapered_pipes() {
        let (z, d) = ([0.0, 0.0, 1.0], [0.0, 0.0, -1.0]);
        let side = |a: f64, b: f64, h: f64| PI * (a + b) * (a - b).hypot(h);
        // SolidCraft's own frustum: radii 10 and 4, 12 tall, tip 20 above the base, axis down.
        let v = json!({"faces": [plane(d, [1.0, 0.0, 0.0], PI * 100.0), plane(z, [1.0, 0.0, 12.0], PI * 16.0), cone([0.0, 0.0, 20.0], d, 0.5, side(10.0, 4.0, 12.0))]});
        let Solid::Cone { r, height } = find(&v).unwrap().solid else { panic!() };
        assert!((r[0] - 10.0).abs() < 1e-9 && (r[1] - 4.0).abs() < 1e-9 && height == 12.0);
        // A shade: 40 to 60 outside, 37 to 57 inside, 100 tall, opening upward.
        let ring = |a: f64, b: f64| PI * (a * a - b * b);
        let v = json!({"faces": [plane(d, [39.0, 0.0, 0.0], ring(40.0, 37.0)), plane(z, [59.0, 0.0, 100.0], ring(60.0, 57.0)), cone([0.0, 0.0, -200.0], z, 0.2, side(40.0, 60.0, 100.0)), cone([0.0, 0.0, -185.0], z, 0.2, side(37.0, 57.0, 100.0))]});
        let f = find(&v).unwrap();
        let Solid::Cup { inner, outer, .. } = f.solid else { panic!() };
        for (got, want) in [(inner[0], 37.0), (inner[1], 57.0), (outer[0], 40.0), (outer[1], 60.0)] { assert!((got - want).abs() < 1e-9) }
        assert_eq!(f.describe(), "Tapered pipe Ø80–120 × 100 mm, 2.94 mm wall");
        let tip = json!({"faces": [plane(d, [1.0, 0.0, 0.0], PI * 100.0), cone([0.0, 0.0, 15.0], d, 2.0 / 3.0, side(10.0, 0.0, 15.0))]});
        assert!(find(&tip).unwrap_err().contains("pointed tip"));
    }
    #[test]
    fn pots_and_boxes() {
        let (z, d) = ([0.0, 0.0, 1.0], [0.0, 0.0, -1.0]);
        let ring = |a: f64, b: f64| PI * (a * a - b * b);
        // A pot: 60 outside, 57 inside, 100 tall, 4 mm floor.
        let v = json!({"faces": [plane(d, [1.0, 0.0, 0.0], ring(60.0, 0.0)), plane(z, [1.0, 0.0, 4.0], ring(57.0, 0.0)), plane(z, [58.0, 0.0, 100.0], ring(60.0, 57.0)), wall([0.0; 3], z, 60.0, TAU * 60.0 * 100.0), wall([0.0; 3], z, 57.0, TAU * 57.0 * 96.0)]});
        let f = find(&v).unwrap();
        assert_eq!((f.solid, f.origin), (Solid::Pipe { r_in: 57.0, r_out: 60.0, height: 96.0 }, [0.0, 0.0, 4.0]));
        assert_eq!(f.floor, [Some(Floor { thick: 4.0, radius: 60.0 }), None]);
        assert_eq!(f.describe(), "Pot Ø120 × 100 mm, 3 mm wall");
        // The same upside down.
        let v = json!({"faces": [plane(z, [1.0, 0.0, 0.0], ring(60.0, 0.0)), plane(d, [1.0, 0.0, -4.0], ring(57.0, 0.0)), plane(d, [58.0, 0.0, -100.0], ring(60.0, 57.0)), wall([0.0; 3], z, 60.0, TAU * 60.0 * 100.0), wall([0.0; 3], z, 57.0, TAU * 57.0 * 96.0)]});
        let f = find(&v).unwrap();
        assert_eq!((f.origin, f.floor[1]), ([0.0, 0.0, -100.0], Some(Floor { thick: 4.0, radius: 60.0 })));
        // A box 80 × 60 × 40 with 3 mm walls, then with a 3 mm floor; its hollow may run any way.
        let sides = |h: f64, c: f64, up: f64| vec![
            plane([1.0, 0.0, 0.0], [40.0, 0.0, 1.0], 60.0 * h), plane([-1.0, 0.0, 0.0], [-40.0, 0.0, 1.0], 60.0 * h), plane([0.0, 1.0, 0.0], [0.0, 30.0, 1.0], 80.0 * h), plane([0.0, -1.0, 0.0], [0.0, -30.0, 1.0], 80.0 * h),
            plane([-1.0, 0.0, 0.0], [37.0, 0.0, 9.0], 54.0 * c), plane([1.0, 0.0, 0.0], [-37.0, 0.0, 9.0], 54.0 * c), plane([0.0, -1.0, 0.0], [0.0, 27.0, 9.0], 74.0 * c), plane([0.0, 1.0, 0.0], [0.0, -27.0, 9.0], 74.0 * c),
            plane(z, [38.0, 0.0, 40.0], 4800.0 - 3996.0), plane(d, [38.0, 0.0, 0.0], if up > 0.0 { 4800.0 } else { 4800.0 - 3996.0 })];
        let f = find(&json!({"faces": sides(40.0, 40.0, 0.0)})).unwrap();
        assert_eq!(f.solid, Solid::Tube { x: 80.0, y: 60.0, inner: [-37.0, 37.0, -27.0, 27.0], height: 40.0 });
        assert_eq!(f.describe(), "Hollow box 80 × 60 × 40 mm, 3 mm wall");
        let mut open = sides(40.0, 37.0, 3.0);
        open.push(plane(z, [1.0, 0.0, 3.0], 3996.0));
        let mut v = json!({"faces": open});
        let f = find(&v).unwrap();
        assert_eq!((f.floor[0], f.origin, f.describe().as_str()), (Some(Floor { thick: 3.0, radius: 0.0 }), [0.0, 0.0, 3.0], "Open box 80 × 60 × 40 mm, 3 mm wall"));
        // Lying on its side: x → z.
        for f in v["faces"].as_array_mut().unwrap() { for k in ["plane_normal", "point"] { let p = v3(&f[k]).unwrap(); f[k] = json!([p[2], p[0], p[1]]) } }
        let f = find(&v).unwrap();
        assert!((dot(cross(f.axes[0], f.axes[1]), f.axes[2]) - 1.0).abs() < 1e-9);
        assert_eq!((f.axes[2], f.floor[0].is_some()), ([1.0, 0.0, 0.0], true));
        // A box with a window cut in it isn't plain.
        v["faces"][0]["area"] = json!(2000.0);
        assert!(find(&v).is_err());
    }
}
