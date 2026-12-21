//! Works out src/sizes.rs: how many triangles a lattice comes to, for the form's size estimate.
//! The form gets too little time to mesh even one cell, so it looks the answer up.
use lattice_generator::{mesher::{self, Params, Solid}, pattern, sizes::{BEND, THICK, WALL}};
use std::f64::consts::PI;
fn main() {
    // A 10 mm cell; everything scales with it.
    let cell = 10.0;
    println!("{}", include_str!("../src/sizes.rs").split("// Below is").next().unwrap().trim_end());
    println!("// Below is written by `cargo run --release --example table`.\n#[rustfmt::skip]\npub const TABLE: [[[[[f32; 2]; {}]; {}]; {}]; 4] = [", THICK.len(), WALL.len(), BEND.len());
    for p in pattern::ALL {
        println!("  [");
        for bend in BEND {
            println!("    [");
            for w in WALL {
                let mut row = String::new();
                for t in THICK {
                    let detail = cell / match p { pattern::Pattern::Iwp => 18.0, pattern::Pattern::Diamond => 14.0, _ => 11.0 } * if bend > 0.0 { 0.75 } else { 1.0 };
                    let stray = if bend > 0.0 { detail * detail / cell / bend } else { 0.0 };
                    let cuts: &[f64] = if t < 0.6 { &[0.0, PI / 2.0] } else { &[0.0] };
                    let best = cuts.iter().map(|cut| {
                        let sample = |n: f64| {
                            let side = n * cell;
                            let m = mesher::build(&Params { solid: Solid::Block { x: t * cell, y: side, height: side }, pattern: p, cell, wall: w * p.max_wall() * cell, bottom: 0.0, top: 0.0, detail, shift: [*cut, 0.0, 0.0], floor: [None; 2], tidy: true, stray, most: 4_000_000 , least: 0.8, trim: 0.0});
                            (m.tris.len() as f64, t * cell * side * side, 2.0 * side * side + 4.0 * t * cell * side)
                        };
                        let ((n1, v1, s1), (n2, v2, s2)) = (sample(1.0), sample(2.0));
                        // A thin wall is nearly all faces, so what counts there is the wall as a whole.
                        let (v, s) = (((n1 * s2 - n2 * s1) / (v1 * s2 - v2 * s1)).max(0.0), ((n2 * v1 - n1 * v2) / (v1 * s2 - v2 * s1)).max(0.0));
                        [v * cell * detail * detail, s * cell * detail]
                    }).max_by(|a, b| (a[0] * t * cell / detail + 2.0 * a[1]).total_cmp(&(b[0] * t * cell / detail + 2.0 * b[1]))).unwrap();
                    row += &format!("[{:.2}, {:.2}], ", best[0], best[1]);
                }
                println!("      [{}],", row.trim_end_matches(", "));
            }
            println!("    ],");
        }
        println!("  ],");
    }
    println!("];");
}
