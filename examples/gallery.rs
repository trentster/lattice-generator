//! Writes a few finished lattices, as the plugin would: `cargo run --release --example gallery -- <folder>`
use lattice_generator::{gltf, mesher::Solid, plan, shape::Found, sheet::Floor};
use serde_json::json;
fn main() {
    let to = std::env::args().nth(1).unwrap();
    let cup = Solid::Cup { inner: [37.0, 57.0], outer: [40.0, 60.0], height: 100.0 };
    let pot = Solid::Pipe { r_in: 57.0, r_out: 60.0, height: 96.0 };
    let tray = Solid::Tube { x: 80.0, y: 60.0, inner: [-37.0, 37.0, -27.0, 27.0], height: 60.0 };
    let f = |thick, radius| [Some(Floor { thick, radius }), None];
    let all = [
        (pot, f(4.0, 60.0), json!({"pattern": "honeycomb"})), (cup, [None; 2], json!({"pattern": "holes"})), (tray, f(3.0, 0.0), json!({"pattern": "squares", "hole": 8})),
        (Solid::Block { x: 120.0, y: 80.0, height: 4.0 }, [None; 2], json!({"pattern": "honeycomb"})), (Solid::Rod { r: 30.0, height: 25.0 }, [None; 2], json!({"pattern": "holes"})),
        (pot, f(4.0, 60.0), json!({"pattern": "gyroid"})), (tray, f(3.0, 0.0), json!({"pattern": "schwarz-p", "cell": 14})), (tray, f(3.0, 0.0), json!({"pattern": "gyroid", "cell": 14})),
        (cup, f(3.0, 39.4), json!({"pattern": "diamond"})), (tray, [None; 2], json!({"pattern": "i-wp"})),
    ];
    for (i, (solid, floor, v)) in all.into_iter().enumerate() {
        let found = Found { solid, floor, origin: [0.0; 3], axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] };
        match plan::make(&found, &v) {
            Ok(m) => {
                println!("{i} {:?}", m.lines);
                let out = gltf::write(&m.mesh, "lattice");
                std::fs::create_dir_all(format!("{to}/{i}")).unwrap();
                std::fs::write(format!("{to}/{i}/lattice.gltf"), out.json).unwrap();
                for (n, b) in out.pieces { std::fs::write(format!("{to}/{i}/{n}"), b).unwrap() }
            }
            Err(e) => println!("{i} {e:?}"),
        }
    }
}
