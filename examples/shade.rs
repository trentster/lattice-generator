//! Native test: `shade <block|pipe|rod> <pattern> <cell> <wall> <bottom> <top> <detail> <out> <dims…>`
use lattice_generator::{gltf, mesher::{self, Solid}, pattern::Pattern};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let v = |i: usize| a[i].parse::<f64>().unwrap();
    let solid = match a[1].as_str() { "block" => Solid::Block { x: v(9), y: v(10), height: v(11) }, "pipe" => Solid::Pipe { r_in: v(9), r_out: v(10), height: v(11) }, "cup" => Solid::Cup { inner: [v(9), v(10)], outer: [v(11), v(12)], height: v(13) }, "cone" => Solid::Cone { r: [v(9), v(10)], height: v(11) }, _ => Solid::Rod { r: v(9), height: v(10) } };
    let t = std::time::Instant::now();
    let m = mesher::build(&mesher::Params { solid, pattern: Pattern::from_id(&a[2]).unwrap(), cell: v(3), wall: v(4), bottom: v(5), top: v(6), detail: v(7), shift: [0.0; 3], floor: [None; 2], tidy: true, stray: 0.0, most: 1_900_000 , least: 0.8, trim: 0.0});
    let f = gltf::write(&m, "lattice");
    println!("{} tris, {} crumbs, {} pieces, {} files, {:?}", m.tris.len(), m.crumbs, m.pieces, f.pieces.len(), t.elapsed());
    std::fs::create_dir_all(&a[8]).unwrap();
    std::fs::write(format!("{}/lattice.gltf", a[8]), f.json).unwrap();
    for (n, b) in f.pieces { std::fs::write(format!("{}/{n}", a[8]), b).unwrap() }
}
