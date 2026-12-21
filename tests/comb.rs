//! The lattice has to hold together by itself: strands joined only by a solid ring or floor are a comb.
//! And by joins thick enough to print: thinner ones are skipped by the slicer, and leave loose strands.
use lattice_generator::{mesher::{self, Solid}, plan, shape::Found, sheet::Floor};
use serde_json::json;

#[test]
fn strands_join_each_other() {
    let (mut built, mut refused, mut shifted, mut bad) = (0, 0, 0, vec![]);
    for t in [1.0, 1.5, 2.0, 3.0] {
        let bodies = [
            ("pipe", Solid::Pipe { r_in: 50.0 - t, r_out: 50.0, height: 60.0 }, 50.0),
            ("small pipe", Solid::Pipe { r_in: 20.0 - t, r_out: 20.0, height: 50.0 }, 20.0),
            ("tapered", Solid::Cup { inner: [25.0 - t, 40.0 - t], outer: [25.0, 40.0], height: 60.0 }, 25.0),
            ("box", Solid::Tube { x: 60.0, y: 45.0, inner: [t - 30.0, 30.0 - t, t - 22.5, 22.5 - t], height: 50.0 }, 0.0),
            ("plate", Solid::Block { x: 80.0, y: t, height: 60.0 }, -1.0),
        ];
        for (name, solid, radius) in bodies { for floor in [false, true] {
            if floor && radius < 0.0 { continue }
            for top in [false, true] { for pattern in ["gyroid", "schwarz-p", "diamond", "i-wp"] { for cell in [7.0, 10.0, 13.0, 18.0] { for wall in [1.0, 1.6] {
                let f = Found { solid, floor: [floor.then_some(Floor { thick: 2.0, radius }), None], origin: [0.0; 3], axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] };
                let v = json!({"pattern": pattern, "cell": cell, "wall": wall, "detail": "draft", "top": top, "bottom": true, "bottom_height": 2, "top_height": 2});
                let Ok(p) = plan::params(&f, &v) else { continue };
                let what = format!("{name} {t} floor {floor} top {top} {pattern} cell {cell} wall {wall}");
                match plan::build(&p) {
                    Ok((q, m)) => {
                        built += 1;
                        if q.shift != [0.0; 3] { shifted += 1 }
                        let b = mesher::build(&plan::bare(&q));
                        // What is left without everything under the minimum.
                        let c = mesher::build(&mesher::Params { trim: 0.76, detail: q.detail.min(q.cell / 14.0), tidy: false, stray: 0.0, ..plan::bare(&q) });
                        if c.pieces != 1 || c.lost > 0.08 { bad.push(format!("{what}: prints as {} pieces, lost {:.3}", c.pieces, c.lost)) }
                        if m.pieces != 1 || b.pieces != 1 || b.lost > 0.03 { bad.push(format!("{what}: {} pieces, lost {:.3}", b.pieces, b.lost)) }
                    }
                    Err(e) => { assert!(e.1.ends_with('.') && e.1.chars().count() <= 160, "{}", e.1); refused += 1; if std::env::var("SHOW").is_ok() { println!("{what}: {}", e.1) } }
                }
            } } } }
        } }
    }
    println!("{built} built, {shifted} shifted, {refused} refused, {} bad", bad.len());
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert!(refused < built, "{refused} refused of {built}");
}

/// The print that came out as loose strands: a 100 mm pipe, its wall and the lattice 1.6 mm, 10 mm cells.
#[test]
fn marks_pipe_prints() {
    let solid = Solid::Pipe { r_in: 48.4, r_out: 50.0, height: 120.0 };
    let f = Found { solid, floor: [None; 2], origin: [0.0; 3], axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] };
    for cell in [9.0, 10.0, 11.0, 12.0, 15.0] {
        let v = json!({"pattern": "gyroid", "cell": cell, "wall": 1.6, "detail": "draft", "top": false, "bottom": true, "bottom_height": 3});
        let (q, _) = plan::build(&plan::params(&f, &v).unwrap()).unwrap();
        let m = mesher::build(&mesher::Params { trim: 1.2, detail: 0.6, tidy: false, stray: 0.0, ..plan::bare(&q) });
        assert!(m.pieces == 1 && m.lost < 0.05, "cell {cell}: {} pieces", m.pieces);
    }
}
