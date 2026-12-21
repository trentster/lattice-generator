//! Turns the form's settings into a lattice: the checks, the suggested cell size, the search for
//! a cut that leaves the lattice in one piece, and the panel's lines.
use crate::mesher::{self, Mesh, Params, Solid, V3};
use crate::pattern::Pattern;
use crate::{sheet, sizes};
use crate::shape::{Found, mm};
use serde_json::Value;
use std::f64::consts::{PI, TAU};

/// Triangles a lattice gets at normal size: a 95 MB STL, under JLCPCB's 100 MB.
const USUAL: f64 = 1.9e6;
/// The most it may take. SolidCraft reads 20 million; 4 million is a 200 MB STL or a 50 MB 3MF.
const MOST: f64 = 4.0e6;
/// Triangles per (mm² of surface / grid spacing²), measured over the patterns.
const DENSITY: f64 = 8.9;
/// STL bytes per triangle, and how many times smaller the same mesh is as 3MF (measured: 3.8 to 4.5).
const STL: f64 = 50.0;
const ZIP: f64 = 4.0;

/// A setting that can't be used: the form field it belongs to, and why.
pub type Refusal = (&'static str, String);

/// Grid steps in one cell at the coarsest grid that still draws the pattern well.
fn least_steps(pattern: Pattern) -> f64 { if matches!(pattern, Pattern::Diamond | Pattern::Iwp) { 9.0 } else { 7.0 } }
fn triangles(pattern: Pattern, solid: &Solid, cell: f64, detail: f64) -> f64 { DENSITY * 2.0 * pattern.area() * solid.load() / cell / (detail * detail) }
/// The smallest cell that keeps this body within `most` triangles.
fn least_cell(pattern: Pattern, solid: &Solid, most: f64) -> f64 { triangles(pattern, solid, 1.0, 1.0 / least_steps(pattern)).div_euclid(1.0).max(0.0).powf(1.0 / 3.0) / most.cbrt() }
fn tidy_up(x: f64) -> f64 { if x > 10.0 { x.ceil() } else { (x * 2.0).ceil() / 2.0 } }

/// A cell size that suits the body: about five cells across, bigger when the wall or the file needs it.
pub fn suggest(found: &Found, pattern: Pattern, wall: f64) -> f64 {
    let s = &found.solid;
    let size = match *s {
        Solid::Pipe { r_in, r_out, height } => (PI * (r_in + r_out) * height).sqrt() / 13.0,
        Solid::Cup { inner, outer, height } => {
            let around = PI * (inner[0] + inner[1] + outer[0] + outer[1]) / 2.0;
            (around * height.hypot((inner[1] + outer[1] - inner[0] - outer[0]) / 2.0)).sqrt() / 13.0
        }
        Solid::Tube { x, y, height, .. } => (2.0 * (x + y) * height).sqrt() / 13.0,
        _ => s.volume().cbrt() / 5.0,
    };
    let least = size.max(wall / (0.7 * pattern.max_wall() * s.narrowing())).max(least_cell(pattern, s, 0.75 * USUAL));
    (if least > 10.0 { least.round().max(least_cell(pattern, s, USUAL)) } else { (least * 2.0).ceil() / 2.0 }).clamp(1.0, 200.0)
}

/// The smallest cell this body can have, when this one is smaller: past it the file is too big.
pub fn too_many(found: &Found, pattern: Pattern, cell: f64) -> Option<f64> {
    let least = least_cell(pattern, &found.solid, MOST);
    (cell < least).then(|| tidy_up(least))
}

/// The thickest lattice these cells can have, when this one is thicker: past it the holes close up.
/// A tapered pipe's smallest cells decide.
pub fn too_thick(solid: Option<&Solid>, pattern: Pattern, cell: f64, wall: f64) -> Option<f64> {
    let most = (pattern.max_wall() * cell * solid.map_or(1.0, Solid::narrowing) * 10.0).floor() / 10.0;
    (wall > most + 1e-9).then_some(most)
}

/// The form's notes for a size past its limit.
pub fn under(least: f64) -> String { format!("Too small: use {} mm or more", mm(least)) }
pub fn over(most: f64) -> String { format!("Too thick: use {} mm or less", mm(most)) }

/// Sizes measured off the shape are shown rounded, so one that rounds to the minimum meets it.
const ROUNDING: f64 = 0.01;

/// The shape itself thinner than the minimum: why, and a line for under Body.
pub fn thin_shape(found: &Found, least: f64) -> Option<(String, String)> {
    let (across, l) = (found.solid.across(), mm(least));
    let fix = format!("Make it {l} mm or thicker, or lower Lattice min. wall.");
    if across < least - ROUNDING {
        let a = mm(across);
        return Some(if found.hollow() { (format!("Your shape's wall is only {a} mm. {fix}"), format!("Wall {a} mm: under {l} mm minimum")) }
            else { (format!("Your shape is only {a} mm thick. {fix}"), format!("Too thin: {a} mm, minimum {l} mm")) });
    }
    let floor = found.floor.iter().flatten().map(|f| f.thick).fold(f64::MAX, f64::min);
    (floor < least - ROUNDING).then(|| (format!("Your shape's floor is only {} mm. {fix}", mm(floor)), format!("Floor {} mm: under {l} mm minimum", mm(floor))))
}

/// Solid ends thinner than the minimum, or leaving less than `need` for the pattern: the field,
/// why, and a line for under it.
pub fn ends_problem(found: &Found, v: &Value, need: f64) -> Option<(&'static str, String, String)> {
    let least = least(v);
    let [bottom, top] = ends(found, v);
    for (h, field, name) in [(top, "top_height", "top"), (bottom, "bottom_height", "bottom")] {
        if h > 0.0 && h < least - 1e-9 { return Some((field, format!("The solid {name} is thinner than your minimum. Make it {} mm or more.", mm(least)), format!("Too thin: use {} mm or more", mm(least)))) }
    }
    if found.solid.height() - bottom - top >= need { return None }
    let note = "Too thick: no room for the lattice".to_string();
    Some(match (bottom > 0.0, top > 0.0) {
        (true, true) => ("top_height", "The solid top and bottom leave no room for the lattice. Make them thinner, or turn one off.".into(), note),
        (false, true) => ("top_height", "The solid top leaves no room for the lattice. Make it thinner, or turn it off.".into(), note),
        (true, false) => ("bottom_height", "The solid bottom leaves no room for the lattice. Make it thinner, or turn it off.".into(), note),
        (false, false) => ("body", "Your shape is too short for a lattice. Make it taller.".into(), "Too short for a lattice".into()),
    })
}

/// The solid bottom and top asked for; none at an end that has a floor of its own.
fn ends(found: &Found, v: &Value) -> [f64; 2] {
    // A plate's faces are where the lattice shows.
    if found.plate() { return [0.0; 2] }
    [("bottom", "bottom_height", 0), ("top", "top_height", 1)].map(|(on, h, k)| if found.floor[k].is_none() && v[on].as_bool().unwrap_or(true) { v[h].as_f64().unwrap_or(3.0) } else { 0.0 })
}

/// The thinnest wall to allow for when none is given: two passes of a 0.4 mm nozzle.
pub const LEAST: f64 = 0.8;
pub fn least(v: &Value) -> f64 { v["min_wall"].as_f64().unwrap_or(LEAST) }
/// The strands' thickness. Auto is twice the thinnest wall that prints: 1.6 mm, as a rule.
pub fn thickness(v: &Value) -> f64 { v["wall"].as_f64().filter(|_| !auto(v, "wall_size")).unwrap_or(2.0 * least(v)) }
pub fn too_thin(x: f64, least: f64) -> Option<String> { (x < least - 1e-9).then(|| format!("Too thin: use {} mm or more", mm(least))) }
/// The least material between holes (Voronoi: its strands). Auto is twice the minimum, as for the lattice.
pub fn gap(v: &Value, web: bool) -> f64 {
    let (size, k) = if web { ("strand_size", "strand") } else { ("gap_size", "gap") };
    v[k].as_f64().filter(|_| v[size] == "custom").unwrap_or(2.0 * least(v))
}
fn auto(v: &Value, size: &str) -> bool { v[size] == "auto" }

/// How smooth: the starting grid against the pattern's usual one, and how far the finished surface
/// may stray from the true one (mm; 0 leaves the grid as it is).
fn level(v: &Value) -> (f64, f64) { match v["detail"].as_str() { Some("draft") => (1.0, 0.0), Some("fine") => (0.65, 0.005), _ => (0.75, 0.01) } }

/// Triangles a lattice with these settings comes to, roughly.
pub fn estimate(found: &Found, v: &Value) -> Option<f64> {
    let p = params(found, v).ok()?;
    // Where the starting grid is already held back, refining fills the rest.
    if p.stray > 0.0 && triangles(p.pattern, &p.solid, p.cell, p.detail) > 0.599 * USUAL { return Some(USUAL) }
    let bend = if p.stray > 0.0 { p.detail * p.detail / (p.cell * p.stray) } else { 0.0 };
    let [per_v, per_s] = sizes::look(p.pattern, bend, p.wall / (p.cell * p.pattern.max_wall()), p.solid.across() / p.cell);
    let open = (p.solid.height() - p.bottom - p.top) / p.solid.height();
    let n = (per_v * p.solid.load() / p.detail + per_s * p.solid.skin()) * open / (p.cell * p.detail);
    Some(if p.stray > 0.0 { n.min(p.most as f64) } else { n }.min(MOST))
}

pub fn params(found: &Found, v: &Value) -> Result<Params, Refusal> {
    let pattern = Pattern::from_id(v["pattern"].as_str().unwrap_or("gyroid")).ok_or(("pattern", "Pick a pattern".to_string()))?;
    let (wall, least) = (thickness(v), least(v));
    if !(0.1..=20.0).contains(&least) { return Err(("min_wall", "Lattice min. wall must be 0.1 to 20 mm.".into())) }
    if let Some((why, _)) = thin_shape(found, least) { return Err(("body", why)) }
    if wall < least - 1e-9 { return Err(("wall", format!("Lattice thickness is under your minimum. Use {} mm or more.", mm(least)))) }
    let cell = v["cell"].as_f64().filter(|_| !auto(v, "cell_size")).unwrap_or_else(|| suggest(found, pattern, wall));
    if !(1.0..=200.0).contains(&cell) { return Err(("cell", "Cell size must be 1 to 200 mm.".into())) }
    if let Some(least) = too_many(found, pattern, cell) { return Err(("cell", format!("Pattern too small: the file would be too big. Use a Cell size of {} mm or more.", mm(least)))) }
    if let Some(most) = too_thick(Some(&found.solid), pattern, cell, wall) {
        return Err(("wall", format!("Lattice too thick for this size of pattern: its holes would close up. Use a bigger Cell size, or a Lattice thickness of {} mm or less.", mm(most))));
    }
    let [bottom, top] = ends(found, v);
    if found.solid.height() < 2.0 { return Err(("body", "Your shape is under 2 mm tall. Make it taller.".into())) }
    if let Some((field, why, _)) = ends_problem(found, v, 2.0) { return Err((field, why)) }
    // The grid asked for, or the finest the usual file size allows, but never too coarse to draw the pattern.
    // Tighter curves need more steps in a cell.
    let fine = match pattern { Pattern::Iwp => 18.0, Pattern::Diamond => 14.0, _ => 11.0 };
    let (grid, stray) = level(v);
    let want = (cell / fine).min(1.25 / found.solid.narrowing().max(0.5)) * grid;
    // Leaves room to refine where that is wanted.
    let usual = (triangles(pattern, &found.solid, cell, 1.0) / if stray > 0.0 { 0.6 * USUAL } else { USUAL }).sqrt();
    let detail = want.max(usual).min((cell / least_steps(pattern)).max(want));
    Ok(Params { solid: found.solid, pattern, cell, wall, bottom, top, detail, shift: [0.0; 3], floor: found.floor, tidy: true, stray, most: USUAL as usize, least, trim: 0.0 })
}

fn whole(m: &Mesh) -> bool { !m.tris.is_empty() && m.pieces == 1 && m.lost < 0.03 }

/// Cuts to try, the plain one first. A thin wall can slice a pattern through its bubbles and miss
/// the necks that join them, leaving rings in mid-air; moving the cut part of a cell joins them.
fn cuts(solid: &Solid) -> Vec<V3> {
    let parts = [0.25, 0.5, 0.125, 0.375, 0.75, 0.625, 0.875].map(|x| x * TAU);
    let mut all = vec![[0.0; 3]];
    match solid {
        Solid::Pipe { .. } | Solid::Cup { .. } => all.extend(parts.map(|x| [0.0, x, 0.0])),
        Solid::Tube { .. } => {
            all.extend(parts.map(|x| [x, x, 0.0]));
            all.extend(parts[..4].iter().map(|x| [*x, -*x, 0.0]));
        }
        _ => {
            for x in &parts[..4] { all.extend([[0.0, 0.0, *x], [*x, 0.0, 0.0], [0.0, *x, 0.0]]) }
            all.extend(parts[..4].iter().map(|x| [*x; 3]));
            all.extend(parts[..4].iter().map(|x| [*x, *x, 0.0]));
        }
    }
    all
}

/// The lattice by itself, without its solid ends and floors.
pub fn bare(p: &Params) -> Params { Params { bottom: 0.0, top: 0.0, floor: [None; 2], ..p.clone() } }

/// Enough of the body to judge a cut by: a few cells of a straight one's height stand for all of it.
fn sample(p: &Params) -> Params {
    let tall = p.solid.height();
    let c = mesher::fitted(tall, p.cell);
    // Not so short that a cell would come out another size, and not a plate lying flat.
    let h = if tall > 3.6 * p.cell && tall > 2.0 * p.solid.across() { 3.0 * c } else { tall };
    let solid = match p.solid {
        Solid::Pipe { r_in, r_out, .. } => Solid::Pipe { r_in, r_out, height: h },
        Solid::Tube { x, y, inner, .. } => Solid::Tube { x, y, inner, height: h },
        // A wide plate: a few cells of it. As many cells, odd or even, as the plate has keeps
        // the pattern centred the same way, so the patch is cut just like the whole.
        Solid::Block { x, y, .. } => {
            let patch = |len: f64| { let n = (len / mesher::fitted(len, p.cell)).round(); let k = if n % 2.0 == 0.0 { 4.0 } else { 3.0 }; if n > k + 1.0 { k * len / n } else { len } };
            Solid::Block { x: patch(x), y: patch(y), height: h }
        }
        Solid::Rod { r, .. } => Solid::Rod { r, height: h },
        other => other,
    };
    let fine = p.cell * p.solid.narrowing() / 14.0;
    let detail = fine.max((triangles(p.pattern, &solid, p.cell, 1.0) / 4e5).sqrt()).min(p.cell / least_steps(p.pattern));
    Params { solid, detail, tidy: false, stray: 0.0, ..p.clone() }
}

/// Whether the lattice still holds together with everything thinner than `thick` gone.
fn holds(sample: &Params, shift: V3, thick: f64) -> bool {
    // A little over, as the grid is coarse.
    let trim = (1.06 * thick).min(0.9 * sample.wall).min(0.9 * sample.solid.across());
    let m = mesher::build(&Params { shift, trim, ..sample.clone() });
    // Nubs at an open end may go.
    !m.tris.is_empty() && m.pieces == 1 && m.lost < 0.08
}

/// The cuts whose strands are joined by at least `least`, thickest joins first. The solid ends
/// don't count: strands joined only by a ring are the teeth of a comb.
fn joined(p: &Params) -> Vec<V3> { sturdy(p, &sample(&bare(p))) }

fn sturdy(p: &Params, sample: &Params) -> Vec<V3> {
    let mut left: Vec<V3> = cuts(&p.solid).into_iter().filter(|s| holds(sample, *s, p.least)).collect();
    let mut rank: Vec<V3> = Vec::new();
    for k in [1.25, 1.5, 1.75, 2.0] {
        if left.len() < 2 || k * p.least > 0.9 * p.wall.min(p.solid.across()) { break }
        let (more, rest): (Vec<V3>, Vec<V3>) = left.iter().partition(|s| holds(sample, **s, k * p.least));
        if more.is_empty() { break }
        rank.splice(0..0, rest);
        left = more;
    }
    left.extend(rank);
    left
}

/// Solid at both ends with less than a cell and a half between: the strands are short bridges, and the ends may join them.
pub fn bridged(p: &Params) -> bool {
    let solid = |thick: f64, k: usize| thick > 0.0 || p.floor[k].is_some();
    solid(p.bottom, 0) && solid(p.top, 1) && p.solid.height() - p.bottom - p.top < 1.5 * p.cell
}

/// The finished lattice, always in one piece; or what to change.
pub fn build(p: &Params) -> Result<(Params, Mesh), Refusal> {
    // Only a body thin for its cells can miss the joins; others take the plain cut.
    let thin = p.solid.across() < 1.5 * p.cell;
    for step in 0..3 {
        let cuts = match step {
            0 if thin => joined(p),
            1 if thin && bridged(p) => sturdy(p, &Params { tidy: false, stray: 0.0, ..p.clone() }),
            2 if !thin => vec![[0.0; 3]],
            _ => continue,
        };
        for shift in cuts.into_iter().take(3) {
            let q = Params { shift, ..p.clone() };
            let ends = q.bottom > 0.0 || q.top > 0.0 || q.floor.iter().any(Option::is_some);
            // The sample stands for the body; now the body itself.
            if step == 0 && ends && !whole(&mesher::build(&Params { tidy: false, stray: 0.0, ..bare(&q) })) { continue }
            let m = mesher::build(&q);
            if whole(&m) { return Ok((q, m)) }
        }
    }
    let what = what(&p.solid);
    Err(if let Some(c) = smaller(p) { ("cell", format!("Pattern too large for this thin {what}. Use a Cell size of {} mm or less.", mm(c))) }
        else { ("pattern", format!("{} too thin for {}. Try another pattern or a thicker {what}.", if what == "wall" { "Wall" } else { "Shape" }, p.pattern.name())) })
}

/// What a lattice that won't hold together is too thin in.
fn what(solid: &Solid) -> &'static str { if matches!(solid, Solid::Pipe { .. } | Solid::Cup { .. } | Solid::Tube { .. }) { "wall" } else { "shape" } }

/// A smaller cell that does hold together.
fn smaller(p: &Params) -> Option<f64> {
    [0.8, 0.65, 0.5, 0.35].iter().map(|k| ((p.cell * k * 2.0).floor() / 2.0).max(1.0)).find(|c| {
        *c < p.cell && p.wall <= p.pattern.max_wall() * c * p.solid.narrowing() && *c >= least_cell(p.pattern, &p.solid, MOST)
            && !joined(&Params { cell: *c, detail: c / least_steps(p.pattern), ..p.clone() }).is_empty()
    })
}

/// Things worth knowing before printing. Short: they are the panel's rows.
pub fn warnings(p: &Params, m: &Mesh) -> Vec<String> {
    let mut w = Vec::new();
    // Over 100 MB as an STL, too big for some print services.
    if m.tris.len() as f64 * STL > 100e6 { w.push("⚠ Big file: save as 3MF".into()) }
    if m.stray > 0.03 { w.push("⚠ Big lattice: made less smooth to fit".into()) }
    // Only resin and powder printing need gaps wide enough to empty.
    if p.pattern.opening() * p.cell * p.solid.narrowing() - p.wall < 1.5 { w.push("⚠ Small gaps may trap resin or powder".into()) }
    w
}

/// Megabytes as the panel says them.
fn mb(x: f64) -> String { if x < 0.95 { format!("{:.1}", x.max(0.1)) } else { format!("{x:.0}") } }
fn sizes(m: &Mesh) -> String { weigh(m.tris.len() as f64) }
pub fn weigh(tris: f64) -> String {
    let stl = tris * STL / 1e6;
    format!("~{} MB STL, {} MB 3MF", mb(stl), mb(stl / ZIP))
}

/// A hole size that suits the body: about a dozen rows across.
pub fn suggest_hole(found: &Found) -> f64 {
    let size = match found.solid {
        Solid::Block { x, y, height } => { let mut s = [x, y, height]; s.sort_by(f64::total_cmp); (s[1] * s[2]).sqrt().min(2.0 * s[1]) / 11.0 }
        Solid::Rod { r, .. } => r / 5.0,
        Solid::Cone { r, .. } => r[0].min(r[1]) / 5.0,
        Solid::Pipe { r_out, height, .. } => (TAU * r_out * height).sqrt().min(3.0 * height) / 18.0,
        Solid::Cup { outer, height, .. } => (PI * (outer[0] + outer[1]) * height).sqrt().min(3.0 * height) / 18.0,
        Solid::Tube { x, y, height, .. } => (2.0 * (x + y) * height).sqrt().min(3.0 * x.min(y)).min(3.0 * height) / 18.0,
    };
    (if size > 6.0 { size.round() } else { (size * 2.0).round() / 2.0 }).clamp(1.0, 100.0)
}

/// The hole size Auto gives: what suits the body, but never too big to fit between the solid ends.
pub fn auto_hole(found: &Found, v: &Value) -> f64 {
    let [bottom, top] = ends(found, v);
    let room = if found.hollow() { 0.8 * (found.solid.height() - bottom - top) } else { f64::MAX };
    let best = suggest_hole(found);
    if best <= room { best } else { ((room * 2.0).floor() / 2.0).max(1.0) }
}

/// Why Voronoi can't be used on a solid body: the form's note, and the whole reason.
pub const HOLLOW: &str = "Needs a hollow shape";
const HOLLOW_WHY: &str = "Voronoi needs a hollow shape, such as a pipe, pot or box. Pick another pattern.";

fn simple(found: &Found, pattern: Pattern, v: &Value) -> Result<sheet::Params, Refusal> {
    let num = |k: &str, d: f64| v[k].as_f64().unwrap_or(d);
    let web = pattern == Pattern::Voronoi;
    if web && !found.hollow() { return Err(("pattern", HOLLOW_WHY.into())) }
    let least = least(v);
    if !(0.1..=20.0).contains(&least) { return Err(("min_wall", "Lattice min. wall must be 0.1 to 20 mm.".into())) }
    if let Some((why, _)) = thin_shape(found, least) { return Err(("body", why)) }
    // Between holes: a strand of the web, or the gap.
    let (between, name) = if web { ("strand", "Strands are") } else { ("gap", "Gap between holes is") };
    let (hole, gap, border) = (v["hole"].as_f64().filter(|_| !auto(v, "hole_size")).unwrap_or_else(|| auto_hole(found, v)), self::gap(v, web), num("border", 5.0));
    if !(0.5..=500.0).contains(&hole) { return Err(("hole", "Hole size must be 0.5 to 500 mm.".into())) }
    if gap < least - 1e-9 { return Err((between, format!("{name} too thin. Use {} mm or more.", mm(least)))) }
    if gap > 200.0 { return Err((between, format!("{name} too thick. Use 200 mm or less."))) }
    if !found.hollow() && border < least - 1e-9 { return Err(("border", format!("Plain edge is too thin. Use {} mm or more.", mm(least)))) }
    let [bottom, top] = ends(found, v);
    let height = found.solid.height();
    if found.hollow() {
        if let Some((field, why, _)) = ends_problem(found, v, 1.0) { return Err((field, why)) }
        if height - bottom - top < hole { return Err(("hole", format!("Holes too big for your shape's height. Use a Hole size of {} mm or less.", mm(((height - bottom - top) * 10.0).floor() / 10.0)))) }
    }
    let p = sheet::Params { solid: found.solid, floor: found.floor, pattern, hole, gap, bottom, top, border: border.max(0.0), seed: num("shuffle", 1.0).max(0.0) as u64 };
    let many = sheet::count(&p);
    if many > sheet::MOST as f64 {
        // Scale hole and gap alike until it fits.
        let least = hole * (many / sheet::MOST as f64).sqrt();
        return Err(("hole", format!("Too many holes: the file would be too big. Use a Hole size of {} mm or more.", mm(tidy_up(least)))));
    }
    Ok(p)
}

/// A finished lattice in the body's own axes, its name, and the panel's lines.
pub struct Made { pub mesh: Mesh, pub name: String, pub lines: Vec<String> }

/// Everything from the form's settings to the lattice.
pub fn make(found: &Found, v: &Value) -> Result<Made, Refusal> {
    // With Auto the number's own field is hidden, so anything to say about it goes to the choice.
    made(found, v).map_err(|(field, why)| (match field { "cell" if auto(v, "cell_size") => "cell_size", "hole" if auto(v, "hole_size") => "hole_size", "wall" if auto(v, "wall_size") => "wall_size",
        "gap" if v["gap_size"] != "custom" => "gap_size", "strand" if v["strand_size"] != "custom" => "strand_size", f => f }, why))
}

fn made(found: &Found, v: &Value) -> Result<Made, Refusal> {
    let pattern = Pattern::from_id(v["pattern"].as_str().unwrap_or("gyroid")).ok_or(("pattern", "Pick a pattern".to_string()))?;
    if pattern.simple() {
        let p = simple(found, pattern, v)?;
        let mesh = sheet::build(&p).map_err(|why| ("hole", why))?;
        let mut lines = vec![format!("{}, {} mm", pattern.name(), mm(p.hole))];
        lines.extend(found.rows());
        lines.extend([if pattern == Pattern::Voronoi { format!("{} mm strands", mm(p.gap)) } else { format!("{} mm gap or more", mm(p.gap)) }, sizes(&mesh)]);
        return Ok(Made { mesh, name: pattern.name().into(), lines });
    }
    let p = params(found, v)?;
    let (p, mesh) = match build(&p) {
        // Auto settles for the size that holds together instead of asking for it.
        Err(("cell", _)) if auto(v, "cell_size") && let Some(cell) = smaller(&p) => build(&params(found, &{ let mut v = v.clone(); v["cell_size"] = "custom".into(); v["cell"] = cell.into(); v })?)
            // Still too big: Auto can't be told to go smaller, so say how.
            .map_err(|(f, why)| (f, why.replace("Use a Cell size", "Set Cell size to Custom and use")))?,
        // A size typed in that doesn't hold together, where Auto's would: say so first.
        Err((f, why)) if !auto(v, "cell_size") && f != "body" => {
            let a = params(found, &{ let mut v = v.clone(); v["cell_size"] = "auto".into(); v })?;
            let holds = |c: f64| !joined(&Params { cell: c, detail: c / least_steps(a.pattern), ..a.clone() }).is_empty();
            if (a.cell - p.cell).abs() > 0.25 && (holds(a.cell) || smaller(&a).is_some()) {
                return Err(("cell_size", format!("Pattern too {} for this thin {}. Set Cell size to Auto.", if p.cell > a.cell { "large" } else { "small" }, what(&a.solid))));
            }
            return Err((f, why));
        }
        other => other?,
    };
    let mut lines = vec![format!("{}, {} mm cells", pattern.name(), mm(p.cell))];
    lines.extend(found.rows());
    lines.extend([format!("{} mm thick lattice", mm(p.wall)), sizes(&mesh)]);
    lines.extend(warnings(&p, &mesh));
    Ok(Made { mesh, name: format!("{} lattice", pattern.name()), lines })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn found(solid: Solid) -> Found { Found { solid, floor: [None; 2], origin: [0.0; 3], axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] } }
    #[test]
    fn schwarz_p_on_thin_pipes_is_one_piece() {
        for (r, w, h, cell) in [(60.0, 8.0, 150.0, 18.0), (40.0, 3.0, 80.0, 15.0), (40.0, 2.0, 80.0, 15.0), (25.0, 3.0, 60.0, 12.0), (60.0, 5.0, 100.0, 20.0)] {
            for ends in [true, false] {
                let f = found(Solid::Pipe { r_in: r - w, r_out: r, height: h });
                let p = params(&f, &json!({"pattern": "schwarz-p", "cell": cell, "top": ends, "bottom": ends})).unwrap();
                let (q, m) = build(&p).unwrap_or_else(|e| panic!("{r} {w} {ends}: {e:?}"));
                println!("Ø{} wall {w} cell {cell} ends {ends}: shift {:.2}, {} pieces, lost {:.3}", 2.0 * r, q.shift[1] / TAU, m.pieces, m.lost);
            }
        }
    }
    #[test]
    fn every_suggested_cell_works() {
        for solid in [Solid::Block { x: 400.0, y: 400.0, height: 400.0 }, Solid::Block { x: 80.0, y: 80.0, height: 80.0 }, Solid::Block { x: 10.0, y: 10.0, height: 12.0 }, Solid::Block { x: 200.0, y: 150.0, height: 8.0 },
            Solid::Pipe { r_in: 140.0, r_out: 150.0, height: 300.0 }, Solid::Pipe { r_in: 37.0, r_out: 40.0, height: 80.0 }, Solid::Pipe { r_in: 20.0, r_out: 100.0, height: 200.0 }, Solid::Rod { r: 25.0, height: 60.0 }, Solid::Rod { r: 150.0, height: 300.0 }, Solid::Rod { r: 5.0, height: 60.0 },
            Solid::Cup { inner: [37.0, 57.0], outer: [40.0, 60.0], height: 100.0 }, Solid::Cup { inner: [92.0, 42.0], outer: [100.0, 50.0], height: 180.0 }, Solid::Cup { inner: [148.0, 58.0], outer: [150.0, 60.0], height: 200.0 },
            Solid::Cup { inner: [10.0, 10.0], outer: [13.0, 40.0], height: 60.0 }, Solid::Cup { inner: [18.0, 78.0], outer: [20.0, 80.0], height: 40.0 }, Solid::Cone { r: [35.0, 12.0], height: 80.0 }, Solid::Cone { r: [20.0, 60.0], height: 50.0 }, Solid::Cone { r: [25.0, 1.0], height: 60.0 }] {
            for pattern in crate::pattern::ALL {
                let f = found(solid);
                let p = params(&f, &json!({"pattern": pattern.id()})).unwrap_or_else(|e| panic!("{solid:?} {pattern:?} {e:?}"));
                let t = std::time::Instant::now();
                let out = build(&p);
                println!("{} {}: cell {} detail {:.2} {}", f.describe(), pattern.name(), p.cell, p.detail, match &out { Ok((q, m)) => format!("{:.2}M shift {:?} {:?}", m.tris.len() as f64 / 1e6, q.shift.map(|s| s / TAU), t.elapsed()), Err(e) => format!("REFUSED {e:?} {:?}", t.elapsed()) });
                if let Ok((_, m)) = out { assert!(m.tris.len() < 4_000_000) }
            }
        }
    }
}
