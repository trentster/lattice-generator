//! Makes the bodies shown in docs/workshop as binary STL files: `pictures <folder>`.
use lattice_generator::{mesher::Solid, plan, shape::Found, sheet::Floor};
use serde_json::{Value, json};
fn main() {
    let dir = std::env::args().nth(1).expect("a folder");
    let f = |solid, floor: Option<(f64, f64)>| Found { solid, floor: [floor.map(|(thick, radius)| Floor { thick, radius }), None], origin: [0.0; 3], axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] };
    let pot = || f(Solid::Pipe { r_in: 36.0, r_out: 40.0, height: 74.0 }, Some((4.0, 40.0)));
    let mut all: Vec<(String, Found, Value)> = Vec::new();
    for p in ["gyroid", "schwarz-p", "diamond", "i-wp"] { all.push((format!("p-{p}"), pot(), json!({"pattern": p, "cell": if p == "gyroid" { 13.0 } else { 15.0 }, "wall": 1.3, "detail": "fine", "top_height": 2.5}))) }
    for (p, h) in [("voronoi", 10.0), ("holes", 7.0), ("squares", 7.0), ("honeycomb", 8.0)] { all.push((format!("p-{p}"), pot(), json!({"pattern": p, "hole": h, "gap": 2.0, "strand": 1.8, "shuffle": 4, "top_height": 2.5}))) }
    let o = |p: &str, c: f64, w: f64| json!({"pattern": p, "cell": c, "wall": w, "detail": "fine", "top_height": 2.5, "bottom_height": 2.5});
    let h = |p: &str, h: f64, g: f64| json!({"pattern": p, "hole": h, "gap": g, "strand": g, "border": 6.0, "shuffle": 2, "top_height": 2.5, "bottom_height": 2.5});
    all.extend([
        ("s-cone".into(), f(Solid::Cone { r: [38.0, 18.0], height: 62.0 }, None), o("schwarz-p", 16.0, 1.6)),
        ("s-cube".into(), f(Solid::Block { x: 52.0, y: 52.0, height: 52.0 }, None), json!({"pattern": "gyroid", "cell": 17.0, "wall": 1.8, "detail": "fine", "top": false, "bottom": false})),
        ("s-taper".into(), f(Solid::Cup { inner: [27.0, 42.0], outer: [30.0, 45.0], height: 72.0 }, None), h("voronoi", 11.0, 1.8)),
        ("s-rod".into(), f(Solid::Rod { r: 26.0, height: 66.0 }, None), o("i-wp", 18.0, 1.5)),
        ("s-pipe".into(), f(Solid::Pipe { r_in: 30.0, r_out: 35.0, height: 70.0 }, None), o("gyroid", 14.0, 1.4)),
        ("s-pot".into(), f(Solid::Pipe { r_in: 35.0, r_out: 38.0, height: 57.0 }, Some((3.0, 38.0))), h("honeycomb", 9.0, 2.0)),
        ("s-box".into(), f(Solid::Tube { x: 88.0, y: 66.0, inner: [-40.0, 40.0, -29.0, 29.0], height: 40.0 }, Some((4.0, 0.0))), h("squares", 7.0, 2.2)),
        ("s-plate".into(), f(Solid::Block { x: 96.0, y: 66.0, height: 3.0 }, None), h("holes", 7.0, 2.0)),
        ("c-shade".into(), f(Solid::Cup { inner: [72.0, 47.0], outer: [75.0, 50.0], height: 130.0 }, None), h("voronoi", 15.0, 2.2)),
        ("c-planter".into(), f(Solid::Cup { inner: [33.0, 44.0], outer: [38.0, 49.0], height: 76.0 }, Some((4.0, 37.5))), o("gyroid", 17.0, 1.6)),
        ("c-cube".into(), f(Solid::Block { x: 44.0, y: 44.0, height: 44.0 }, None), json!({"pattern": "schwarz-p", "cell": 14.7, "wall": 1.6, "detail": "fine", "top": false, "bottom": false})),
    ]);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, found, v) in all {
        let m = plan::make(&found, &v).unwrap_or_else(|e| panic!("{name}: {e:?}")).mesh;
        let mut b = vec![0u8; 80];
        b.extend((m.tris.len() as u32).to_le_bytes());
        for t in &m.tris {
            b.extend([0u8; 12]);
            for i in t { for c in m.points[*i as usize] { b.extend((c as f32).to_le_bytes()) } }
            b.extend([0u8; 2]);
        }
        println!("{name}: {} triangles, {}", m.tris.len(), found.describe());
        std::fs::write(format!("{dir}/{name}.stl"), b).unwrap();
    }
}
