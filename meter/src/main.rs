//! Runs the built plugin under SolidCraft's own limits and fails if it comes near any: form updates
//! (10 million fuel, 16 MiB and 250 ms, fixed for every plugin), and the biggest lattices against
//! what plugin.json asks for.
use serde_json::{Value, json};
use std::{cell::Cell, f64::consts::PI, time::Instant};
use wasmtime::{Config, Engine, Store, StoreLimits, StoreLimitsBuilder, component::{Component, Linker, Val}};

const FUEL: u64 = 10_000_000;
struct State { limits: StoreLimits, kept: Vec<(String, String)>, wrote: usize, calls: usize }

fn plane(n: [f64; 3], p: [f64; 3], area: f64) -> Value { json!({"surface_type": "plane", "plane_normal": n, "point": p, "area": area}) }
fn round(r: f64, h: f64) -> Value { json!({"surface_type": "cylinder", "plane_normal": null, "area": 2.0 * PI * r * h, "cylinder": {"origin": [0, 0, 0], "axis": [0, 0, 1], "radius": r}}) }
fn cone(a: f64, b: f64, h: f64) -> Value {
    let t = (b - a) / h;
    json!({"surface_type": "cone", "plane_normal": null, "area": PI * (a + b) * (b - a).hypot(h), "cone": {"apex": [0.0, 0.0, -a / t], "axis": [0, 0, 1], "half_angle_deg": t.atan().to_degrees()}})
}
fn ring(a: f64, b: f64) -> f64 { PI * (a * a - b * b) }
fn block(x: f64, y: f64, z: f64) -> Vec<Value> {
    vec![plane([0., 0., -1.], [0., 0., 0.], x * y), plane([0., 0., 1.], [0., 0., z], x * y), plane([1., 0., 0.], [x / 2., 0., 1.], y * z), plane([-1., 0., 0.], [-x / 2., 0., 1.], y * z), plane([0., 1., 0.], [0., y / 2., 1.], x * z), plane([0., -1., 0.], [0., -y / 2., 1.], x * z)]
}
fn bodies() -> Vec<(&'static str, Vec<Value>)> {
    let pot = |r: f64, w: f64, h: f64| vec![plane([0., 0., -1.], [1., 0., 0.], ring(r, 0.)), plane([0., 0., 1.], [1., 0., w], ring(r - w, 0.)), plane([0., 0., 1.], [r - w / 2., 0., h], ring(r, r - w)), round(r, h), round(r - w, h - w)];
    let pipe = |r: f64, w: f64, h: f64| vec![plane([0., 0., -1.], [r - w / 2., 0., 0.], ring(r, r - w)), plane([0., 0., 1.], [r - w / 2., 0., h], ring(r, r - w)), round(r, h), round(r - w, h)];
    let up = |v: &mut Vec<Value>| { for f in v.iter_mut() { if f["cone"]["apex"][2] == -185.0 { f["area"] = json!(PI * 94.0 * 20f64.hypot(100.0)) } } };
    let mut taper = vec![plane([0., 0., -1.], [39., 0., 0.], ring(40., 37.)), plane([0., 0., 1.], [59., 0., 100.], ring(60., 57.)), cone(40., 60., 100.), cone(37., 57., 100.)];
    up(&mut taper);
    let (x, y, z, w) = (100.0, 80.0, 60.0, 4.0);
    let mut tray = block(x, y, z);
    tray[1] = plane([0., 0., 1.], [x / 2. - 1., 0., z], x * y - (x - 2. * w) * (y - 2. * w));
    tray.extend([plane([0., 0., 1.], [0., 0., w], (x - 2. * w) * (y - 2. * w)), plane([-1., 0., 0.], [x / 2. - w, 0., 9.], (y - 2. * w) * (z - w)), plane([1., 0., 0.], [w - x / 2., 0., 9.], (y - 2. * w) * (z - w)), plane([0., -1., 0.], [0., y / 2. - w, 9.], (x - 2. * w) * (z - w)), plane([0., 1., 0.], [0., w - y / 2., 9.], (x - 2. * w) * (z - w))]);
    vec![
        ("pipe", pipe(50., 2., 50.)), ("big pipe", pipe(100., 6., 180.)), ("pot", pot(60., 3., 100.)), ("tapered pipe", taper), ("open box", tray),
        ("cube", block(50., 50., 50.)), ("big block", block(200., 200., 200.)), ("plate", block(120., 80., 3.)),
        ("cylinder", vec![plane([0., 0., -1.], [0., 0., 0.], ring(25., 0.)), plane([0., 0., 1.], [0., 0., 60.], ring(25., 0.)), round(25., 60.)]),
        ("cone", vec![plane([0., 0., -1.], [0., 0., 0.], ring(40., 0.)), plane([0., 0., 1.], [0., 0., 80.], ring(60., 0.)), cone(40., 60., 80.)]),
    ]
}

thread_local!(static FACES: Cell<Option<String>> = const { Cell::new(None) });

fn main() {
    let mut config = Config::new();
    config.wasm_component_model(true).consume_fuel(true);
    let engine = Engine::new(&config).unwrap();
    let plugin = std::env::args().nth(1).unwrap_or("../dist/lattice-generator/plugin.wasm".into());
    let component = Component::from_file(&engine, &plugin).expect("build the plugin first: ./build.sh");
    let mut linker: Linker<State> = Linker::new(&engine);
    linker.allow_shadowing(true);
    linker.define_unknown_imports_as_traps(&component).unwrap();
    let ok = |s: String| Val::Result(Ok(Some(Box::new(Val::String(s)))));
    linker.instance("craft:plugin/commands@0.2.0").unwrap().func_new("run", move |_, _, args, out| {
        let Val::String(name) = &args[0] else { unreachable!() };
        assert_eq!(name, "model.faces", "a form update may only read");
        out[0] = ok(FACES.with(|f| { let s = f.take(); f.set(s.clone()); s.unwrap() }));
        Ok(())
    }).unwrap();
    linker.instance("craft:plugin/user-storage@0.2.0").unwrap().func_new("get", |store, _, args, out| {
        let Val::String(key) = &args[0] else { unreachable!() };
        let found = store.data().kept.iter().find(|k| k.0 == *key).map(|k| Box::new(Val::String(k.1.clone())));
        out[0] = Val::Result(Ok(Some(Box::new(Val::Option(found)))));
        Ok(())
    }).unwrap();
    linker.instance("craft:plugin/design-state@0.2.0").unwrap().func_new("get-token", move |_, _, _, out| { out[0] = ok(r#"{"document_id":"d1","revision":"1"}"#.into()); Ok(()) }).unwrap();

    let done = Val::Result(Ok(None));
    linker.instance("craft:plugin/control@0.2.0").unwrap().func_new("progress", |mut store, _, _, _| { store.data_mut().calls += 1; Ok(()) }).unwrap();
    let d = done.clone();
    linker.instance("craft:plugin/user-storage@0.2.0").unwrap().func_new("set", move |_, _, _, out| { out[0] = d.clone(); Ok(()) }).unwrap();
    let d = done.clone();
    linker.instance("craft:plugin/files@0.2.0").unwrap().func_new("write-file", move |mut store, _, args, out| {
        let Val::List(bytes) = &args[2] else { unreachable!() };
        assert!(bytes.len() <= 1 << 20, "a file over 1 MiB");
        let s = store.data_mut();
        (s.wrote, s.calls) = (s.wrote + bytes.len(), s.calls + 1);
        out[0] = d.clone();
        Ok(())
    }).unwrap();
    for name in ["set-data", "clear-data", "show-panel"] {
        let d = done.clone();
        linker.instance("craft:plugin/ui@0.2.0").unwrap().func_new(name, move |_, _, _, out| { if let Some(o) = out.first_mut() { *o = d.clone() } Ok(()) }).unwrap();
    }

    let show = std::env::var("SHOW").is_ok();
    let (mut worst, mut slow, mut runs, mut failed) = (0, 0.0f64, 0, 0);
    for (name, faces) in bodies() {
        FACES.with(|f| f.set(Some(json!({"faces": faces}).to_string())));
        for pattern in ["gyroid", "schwarz-p", "diamond", "i-wp", "voronoi", "holes", "squares", "honeycomb"] {
            for detail in ["draft", "smooth", "fine"] { for (preset, cell) in [("default", 3.0f64), ("default", 13.0), ("default", 40.0), ("default", 0.0), ("last", 0.0)] {
                let size = if cell > 0.0 { "custom" } else { "auto" };
                let mut values = json!({"preset": preset, "cell_size": size, "hole_size": size, "body": [{"type": "body", "name": "Body1"}], "pattern": pattern, "cell": cell.max(1.0), "min_wall": 0.8, "wall_size": size, "wall": 1.6, "detail": detail, "hole": 8, "gap": 2, "strand": 2, "shuffle": 1, "border": 5, "top": true, "top_height": 3, "bottom": true, "bottom_height": 3});
                let kept = vec![("settings".to_string(), values.to_string()), ("made".to_string(), json!({"body": "Body1", "document": "d1", "ready": false, "name": "x", "settings": values}).to_string())];
                // Last used: the form still sends its own defaults.
                if preset == "last" { values["pattern"] = json!("gyroid"); values["detail"] = json!("smooth"); values.as_object_mut().unwrap().remove("wall"); }
                let mut store = Store::new(&engine, State { limits: StoreLimitsBuilder::new().memory_size(16 << 20).build(), kept, wrote: 0, calls: 0 });
                store.limiter(|s| &mut s.limits);
                store.set_fuel(FUEL).unwrap();
                let start = Instant::now();
                let plugin = linker.instantiate(&mut store, &component).unwrap();
                let (_, provider) = plugin.get_export(&mut store, None, "craft:plugin/dialog-provider@0.2.0").unwrap();
                let (_, update) = plugin.get_export(&mut store, Some(&provider), "update-fields").unwrap();
                let update = plugin.get_func(&mut store, update).unwrap();
                let mut out = [Val::Bool(false)];
                let done = update.call(&mut store, &[Val::String("lattice".into()), Val::String(values.to_string())], &mut out);
                let (used, ms) = (FUEL - store.get_fuel().unwrap(), start.elapsed().as_secs_f64() * 1e3);
                (worst, slow, runs) = (worst.max(used), slow.max(ms), runs + 1);
                let reply = match (&done, &out[0]) { (Ok(()), Val::Result(Ok(Some(v)))) => match &**v { Val::String(s) => s.clone(), _ => String::new() }, _ => String::new() };
                let good = serde_json::from_str::<Value>(&reply).is_ok_and(|v| {
                    // One line each, and Last used names the pattern it brings back.
                    let notes = v.as_object().unwrap().values().all(|f| f["hint"].as_str().is_none_or(|h| h.chars().count() <= 38));
                    let back = if preset == "last" { v["pattern"]["default"] == pattern && v["detail"]["default"] == detail } else { v["pattern"].get("default").is_none() };
                    notes && back && v["body"]["hint"].as_str().is_some_and(|h| h.starts_with(|c: char| c.is_uppercase()))
                });
                if !good { failed += 1 }
                if !good || (show && detail == "smooth") {
                    let v: Value = serde_json::from_str(&reply).unwrap_or_default();
                    let note = |k: &str| v[k]["hint"].as_str().unwrap_or("-").to_string();
                    println!("{name}, {pattern}, {preset} {cell}: {} | {} | {} | {} | {} | {} | {}{}", note("body"), note("pattern"), note("cell_size"), note("cell"), note("hole_size"), note(if size == "auto" { "wall_size" } else { "wall" }), note("detail"), done.err().map_or(String::new(), |e| format!(" | {}", e.root_cause())));
                }
            } }
        }
    }
    println!("{runs} form updates, {failed} failed; most fuel {worst} of {FUEL}, slowest {slow:.1} ms of 250");
    assert!(failed == 0 && worst < FUEL / 2, "too close to SolidCraft's limit");

    let manifest: Value = serde_json::from_str(&std::fs::read_to_string("../plugin.json").unwrap()).unwrap();
    let (fuel, memory) = (manifest["runtime"]["limits"]["fuel"].as_u64().unwrap(), manifest["runtime"]["limits"]["memory_mib"].as_u64().unwrap() as usize);
    for (name, faces) in bodies().into_iter().filter(|b| ["pipe", "big pipe", "cube", "big block", "cone"].contains(&b.0)) {
        FACES.with(|f| f.set(Some(json!({"faces": faces}).to_string())));
        for pattern in ["gyroid", "schwarz-p", "diamond", "i-wp"] {
            let cell = match name { "big block" => 30, "big pipe" => 25, "cone" => 18, _ => 13 };
            let values = json!({"body": [{"type": "body", "name": "Body1"}], "pattern": pattern, "cell_size": "custom", "cell": cell, "wall_size": "custom", "wall": 1.6, "detail": "fine", "top": true, "top_height": 3, "bottom": true, "bottom_height": 3});
            let mut store = Store::new(&engine, State { limits: StoreLimitsBuilder::new().memory_size(memory << 20).build(), kept: vec![], wrote: 0, calls: 0 });
            store.limiter(|s| &mut s.limits);
            store.set_fuel(fuel).unwrap();
            let start = Instant::now();
            let plugin = linker.instantiate(&mut store, &component).unwrap();
            let (_, entry) = plugin.get_export(&mut store, None, "craft:plugin/entry@0.2.0").unwrap();
            let (_, execute) = plugin.get_export(&mut store, Some(&entry), "execute").unwrap();
            let execute = plugin.get_func(&mut store, execute).unwrap();
            let mut out = [Val::Bool(false)];
            let done = execute.call(&mut store, &[Val::String("lattice".into()), Val::String(values.to_string())], &mut out);
            let used = 1.0 - store.get_fuel().unwrap() as f64 / fuel as f64;
            let good = done.is_ok() && matches!(&out[0], Val::Result(Ok(_)));
            println!("build {name}, {pattern}: {:.1} % of the fuel, {:.1} s, {:.0} MB written in {} calls{}", used * 100.0, start.elapsed().as_secs_f64(), store.data().wrote as f64 / 1e6, store.data().calls, if good { String::new() } else { format!(" FAILED {done:?} {:?}", out[0]) });
            assert!(good && used < 0.5);
        }
    }
}
