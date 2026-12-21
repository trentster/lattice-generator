//! What a printer makes of thin lattices: how thick the joins are, for many bodies. `joins [wall]`
use lattice_generator::{mesher::{self, Params, Solid}, plan, shape::Found};
use serde_json::json;
fn main() {
    for t in [1.0, 1.2, 1.6, 2.0, 3.0] {
        let bodies = [
            ("pipe", Solid::Pipe { r_in: 50.0 - t, r_out: 50.0, height: 120.0 }),
            ("tapered", Solid::Cup { inner: [40.0 - t, 60.0 - t], outer: [40.0, 60.0], height: 100.0 }),
            ("box", Solid::Tube { x: 80.0, y: 60.0, inner: [t - 40.0, 40.0 - t, t - 30.0, 30.0 - t], height: 70.0 }),
            ("plate", Solid::Block { x: 90.0, y: t, height: 70.0 }),
        ];
        for (name, solid) in bodies { for pattern in ["gyroid", "schwarz-p", "diamond", "i-wp"] { for cell in [0.0, 10.0] {
            let f = Found { solid, floor: [None; 2], origin: [0.0; 3], axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] };
            let mut v = json!({"pattern": pattern, "detail": "draft", "top": false, "bottom": name != "plate"});
            if cell > 0.0 { v["cell"] = json!(cell) }
            let start = std::time::Instant::now();
            match plan::params(&f, &v).and_then(|p| plan::build(&p)) {
                Ok((q, _)) => {
                    let took = start.elapsed().as_secs_f64();
                    let thick = (1..=16).map(|k| k as f64 * 0.1).take_while(|t| *t < 0.92 * q.wall.min(solid.across())).take_while(|t| {
                        let m = mesher::build(&Params { trim: *t, detail: q.detail.min(q.cell / 14.0), tidy: false, stray: 0.0, ..plan::bare(&q) });
                        m.pieces == 1 && m.lost < 0.05
                    }).last().unwrap_or(0.0);
                    println!("{name} {t} {pattern} cell {}: cut {:?} joins {thick:.1} mm{} {took:.1} s", q.cell, q.shift.map(|s| s / std::f64::consts::TAU), if thick < 0.79_f64.min(0.8 * solid.across()) { " <-- WEAK" } else { "" });
                }
                Err(e) => println!("{name} {t} {pattern} cell {cell}: refused: {} ({:.1} s)", e.1, start.elapsed().as_secs_f64()),
            }
        } } }
    }
}
