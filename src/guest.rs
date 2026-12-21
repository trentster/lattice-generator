//! The SolidCraft side. Two entries make a lattice, because SolidCraft releases a run's files
//! only once that run has succeeded: `lattice` writes the mesh and shows the Ready panel, whose
//! button runs `add`. Nothing here opens a form: one opened by a plugin (`forms.open`) can get stuck on
//! "The design changed", seen on 0.60.2 and 0.67.
wit_bindgen::generate!({ path: "wit", world: "panel-dialog-plugin" });

use crate::{gltf, pattern::Pattern, plan, shape};
use craft::plugin::types::{Datum, FieldFailure, PluginError, Value as Cell};
use craft::plugin::ui::{self, ButtonSpec, Column, Declarations, DockZone, Layout, Node, PanelSpec, SelectionMode, TableSpec, UiEvent, Widget};
use craft::plugin::{commands, control, design_state, files, user_storage};
use serde_json::{Value, json};

/// The folder the person picks when installing: the mesh passes through it.
const FOLDER: &str = "lattice-files";
const PANEL: &str = "ready";
/// The panel's buttons: label, icon, entry.
const BUTTONS: [(&str, Option<&str>, &str); 2] = [("Place lattice", Some("icons/lattice.svg"), "add"), ("Cancel", None, "cancel")];
/// Under the panel's button and details.
const NOTE: &str = "Place swaps your shape for the lattice. The original is hidden, not deleted.";
/// The settings Last used brings back: those of the last lattice built.
const KEPT: [&str; 19] = ["pattern", "min_wall", "cell_size", "cell", "wall_size", "wall", "detail", "hole_size", "hole", "gap_size", "gap", "strand_size", "strand", "shuffle", "border", "top", "top_height", "bottom", "bottom_height"];
/// The pattern the form starts with; the same as in plugin.json.
const FIRST: &str = "gyroid";

fn bad(field: &str, reason: String) -> PluginError { PluginError::InvalidInput(FieldFailure { field: field.into(), reason }) }
fn run(command: &str, args: Value) -> Result<Value, PluginError> { Ok(serde_json::from_str(&commands::run(command, &args.to_string())?).unwrap_or(Value::Null)) }
fn stored(key: &str) -> Value { user_storage::get(key).ok().flatten().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null) }
fn picked(v: &Value) -> Option<&str> { v["body"][0]["name"].as_str() }
fn document() -> Value { design_state::get_token().ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()).map_or(Value::Null, |t| t["document_id"].clone()) }

/// What the shape is and where it stands, to tell at Place whether it has changed since the build.
fn print(found: &shape::Found) -> String {
    let r = |c: f64, k: f64| (c * k).round() + 0.0;
    format!("{} {:?} {:?}", found.describe(), found.origin.map(|c| r(c, 100.0)), found.axes.map(|a| a.map(|c| r(c, 1e4))))
}

fn make(v: &Value) -> Result<Value, PluginError> {
    let body = picked(v).ok_or_else(|| bad("body", "No shape picked. Click your shape, then Build lattice.".into()))?;
    let found = shape::find(&run("model.faces", json!({"body": body}))?).map_err(|why| bad("body", why))?;
    control::progress(0.05, "Building your lattice");
    let plan::Made { mut mesh, name, lines } = plan::make(&found, v).map_err(|(field, why)| bad(field, why))?;
    for q in &mut mesh.points { *q = found.world(*q) }
    let out = gltf::write(&mesh, "lattice");
    let count = out.pieces.len();
    for (i, (name, bytes)) in out.pieces.iter().enumerate() {
        control::progress(0.5 + 0.5 * i as f32 / count as f32, &format!("Writing piece {} of {count}", i + 1));
        files::write_file(FOLDER, name, bytes)?;
    }
    files::write_file(FOLDER, "lattice.gltf", out.json.as_bytes())?;

    let kept: serde_json::Map<String, Value> = KEPT.iter().filter_map(|k| Some((k.to_string(), v.get(*k)?.clone()))).collect();
    user_storage::set("settings", &Value::Object(kept).to_string())?;
    user_storage::set("made", &json!({"body": body, "document": document(), "name": name, "ready": true, "shape": print(&found), "settings": v}).to_string())?;
    ui::show_panel(PANEL, true)?;
    ui::clear_data(PANEL)?;
    let cells: Vec<Datum> = lines.iter().enumerate().flat_map(|(i, line)| {
        [Datum { path: format!("/summary/{i}/id"), value: Cell::Text(i.to_string()) }, Datum { path: format!("/summary/{i}/line"), value: Cell::Text(line.clone()) }]
    }).collect();
    ui::set_data(PANEL, &cells)?;
    Ok(json!({"summary": lines, "triangles": mesh.tris.len(), "files": count, "next": "run lattice-generator.add to place it"}))
}

/// Places the last lattice built, and hides the shape it was built from. Only into the design it
/// was built in, and only while that shape is as it was.
fn add() -> Result<Value, PluginError> {
    let no = |why: &str| Err(PluginError::Unsupported(why.into()));
    let mut made = stored("made");
    let Some(name) = made["name"].as_str().filter(|_| made["ready"] == true).map(String::from) else { return no("No lattice is waiting to be placed. Click Lattice and build one first.") };
    let body = made["body"].as_str().unwrap_or_default().to_string();
    if made["document"] != document() { return no("This lattice was built in another design. Click Lattice and build it again here.") }
    let here = run("document.inspect", json!({"timeline": false, "bodies": "names", "sketches": false, "measure": false}))?;
    if !here["bodies"].as_array().is_some_and(|b| b.iter().any(|x| x.as_str() == Some(body.as_str()))) {
        return no("The shape this lattice was built from isn't in this design any more. Click Lattice and build again.");
    }
    let now = shape::find(&run("model.faces", json!({"body": body}))?).ok().map(|f| print(&f));
    if made["shape"].is_string() && now.as_deref() != made["shape"].as_str() { return no("Your shape has changed since this lattice was built. Click Lattice and build again.") }
    control::progress(0.1, "Placing your lattice");
    let reply = run("file.insert_mesh", json!({"path": format!("grant:{FOLDER}/lattice.gltf"), "name": name, "up": "z", "crease_angle_degrees": 30}))?;
    run("browser.visibility", json!({"items": [body], "visible": false}))?;
    // Placed once: the panel's button can't place it again.
    made["ready"] = json!(false);
    user_storage::set("made", &made.to_string())?;
    ui::show_panel(PANEL, false)?;
    Ok(json!({"inserted": reply, "hidden": body}))
}

fn field<'a>(patch: &'a mut serde_json::Map<String, Value>, name: &str) -> &'a mut Value { patch.entry(name).or_insert_with(|| json!({})) }
fn hide(patch: &mut serde_json::Map<String, Value>, name: &str) { field(patch, name)["visible"] = json!(false) }
fn hint(patch: &mut serde_json::Map<String, Value>, field: &str, text: String) { patch.entry(field).or_insert_with(|| json!({}))["hint"] = json!(text) }

/// Forgets the waiting lattice. The settings stay, for next time.
fn cancel() -> Result<Value, PluginError> {
    let mut made = stored("made");
    if made.is_object() {
        made["ready"] = json!(false);
        user_storage::set("made", &made.to_string())?;
    }
    ui::show_panel(PANEL, false)?;
    Ok(json!({"cancelled": true}))
}

struct Plugin;
impl exports::craft::plugin::entry::Guest for Plugin {
    fn execute(entry: String, params: String) -> Result<String, PluginError> {
        let v: Value = serde_json::from_str(&params).map_err(|e| bad("params", e.to_string()))?;
        match entry.as_str() {
            "lattice" => make(&v),
            "add" => add(),
            "cancel" => cancel(),
            _ => Err(PluginError::Unsupported(format!("unknown entry {entry}"))),
        }.map(|v| v.to_string())
    }
}

impl exports::craft::plugin::dialog_provider::Guest for Plugin {
    /// Fills in the last lattice's settings when Last used is picked, names the body, says what Auto
    /// comes to, and warns early. Every reply carries the settings: a reply replaces the one before it.
    ///
    /// The form opens on Default, not on the last settings: Restore defaults sends exactly what
    /// opening does, so whatever the form opens with is what that button brings back.
    ///
    /// SolidCraft allows this 10 million fuel, 16 MiB and 250 ms whatever the manifest asks for, so
    /// nothing here may mesh; `meter/` checks it.
    fn update_fields(_entry: String, values: String) -> Result<String, PluginError> {
        let given: Value = serde_json::from_str(&values).unwrap_or(Value::Null);
        let mut last = stored("settings");
        // Before 0.9.5 the thickness was always typed in; before 0.9.6 the gap and strands too.
        if last["wall"].is_number() && last["wall_size"].is_null() { last["wall_size"] = json!("custom") }
        for (k, size) in [("gap", "gap_size"), ("strand", "strand_size")] {
            if last[size].is_null() && let Some(x) = last[k].as_f64() { last[size] = json!(if x == 2.0 { "auto" } else { "custom" }) }
        }
        let mut patch = serde_json::Map::new();
        // Nothing to bring back before the first lattice.
        if !last.is_object() { field(&mut patch, "preset")["choices"] = json!(["default"]) }
        let again = given["preset"] == "last" && last.is_object();
        // What the form shows: a field this reply fills in is still sent with its own default.
        let mut v = given.clone();
        // Whether a pattern filled in here may since have been changed back by hand: it looks the same.
        let mut unsure = false;
        if again {
            // "normal" is from before 0.9.1; a value the form doesn't know would lose it the whole reply.
            for k in KEPT { if let Some(x) = last.get(k).filter(|x| **x != "normal") { patch.insert(k.into(), json!({"default": x})); } }
            if given["pattern"] == FIRST && last["pattern"].as_str().is_some_and(|p| p != FIRST) {
                v["pattern"] = last["pattern"].clone();
                unsure = true;
            }
            for (k, first) in [("cell_size", json!("auto")), ("hole_size", json!("auto")), ("wall_size", json!("auto")), ("gap_size", json!("auto")), ("strand_size", json!("auto")), ("min_wall", json!(plan::LEAST)), ("detail", json!("smooth"))] {
                if (given[k].is_null() || given[k] == first) && let Some(x) = last.get(k).filter(|x| **x != "normal") { v[k] = x.clone() }
            }
            for k in ["cell", "hole", "wall", "gap", "strand"] { if given[k].is_null() && let Some(x) = last.get(k) { v[k] = x.clone() } }
        }
        let pattern = v["pattern"].as_str().and_then(Pattern::from_id);
        let (wall, least) = (plan::thickness(&v), plan::least(&v));
        let custom = |k: &str| v[k] == "custom";
        let found = match picked(&v) {
            Some(body) => match shape::find(&run("model.faces", json!({"body": body}))?) {
                Ok(found) => { hint(&mut patch, "body", plan::thin_shape(&found, least).map_or_else(|| found.note(), |t| t.1)); Some(found) }
                Err(why) => { hint(&mut patch, "body", shape::brief(&why).into()); None }
            },
            None => None,
        };
        if let Some(found) = &found {
            let organic = pattern.filter(|p| !p.simple()).unwrap_or(Pattern::Gyroid);
            let best = plan::suggest(found, organic, wall);
            let many = v["cell"].as_f64().and_then(|c| plan::too_many(found, organic, c)).map(plan::under);
            // In a thin wall I-WP may need smaller cells to hold together, found only when it is built.
            // The other patterns build at the size shown.
            let about = if organic == Pattern::Iwp && found.solid.across() < 1.5 * best { "About " } else { "" };
            if !custom("cell_size") { hint(&mut patch, "cell_size", format!("{about}{} mm for this shape", shape::mm(best))) }
            hint(&mut patch, "cell", many.unwrap_or_else(|| format!("Suggested: {} mm", shape::mm(best))));
            if pattern == Some(organic) && let Some(n) = plan::estimate(found, &v) { hint(&mut patch, "detail", plan::weigh(n)) }
            let hole = plan::auto_hole(found, &v);
            if !custom("hole_size") { hint(&mut patch, "hole_size", format!("{} mm for this shape", shape::mm(hole))) }
            hint(&mut patch, "hole", format!("Suggested: {} mm", shape::mm(hole)));
            if pattern == Some(Pattern::Voronoi) && !found.hollow() { hint(&mut patch, "pattern", plan::HOLLOW.into()) }
            // Settings that mean nothing for this body stay out of the way.
            if found.hollow() { hide(&mut patch, "border") }
            let flat = !found.hollow() && (found.plate() || (pattern.is_some_and(Pattern::simple) && !unsure));
            for (k, name) in [(0, "bottom"), (1, "top")] {
                if flat || found.floor[k].is_some() { hide(&mut patch, name); hide(&mut patch, &format!("{name}_height")) }
            }
            let simple = pattern.is_some_and(Pattern::simple);
            if !flat && let Some((field, _, note)) = plan::ends_problem(found, &v, if simple { 1.0 } else { 2.0 }) { hint(&mut patch, field, note) }
            if simple && !found.hollow() && let Some(why) = v["border"].as_f64().and_then(|x| plan::too_thin(x, least)) { hint(&mut patch, "border", why) }
        }
        let twice = format!("{} mm, twice the minimum", shape::mm(2.0 * least));
        for k in ["wall_size", "gap_size", "strand_size"] { if !custom(k) { hint(&mut patch, k, twice.clone()) } }
        for k in ["wall", "gap", "strand"] { if let Some(why) = v[k].as_f64().and_then(|x| plan::too_thin(x, least)) { hint(&mut patch, k, why) } }
        if let Some(p) = pattern.filter(|p| !p.simple()) {
            let cell = v["cell"].as_f64().filter(|_| custom("cell_size")).or_else(|| found.as_ref().map(|f| plan::suggest(f, p, wall)));
            if let Some(c) = cell && let Some(why) = plan::too_thick(found.as_ref().map(|f| &f.solid), p, c, wall).map(plan::over) { hint(&mut patch, if custom("wall_size") { "wall" } else { "wall_size" }, why) }
        }
        debug_assert!(patch.values().all(|f| f["hint"].as_str().is_none_or(|h| h.chars().count() <= shape::LINE)));
        Ok(Value::Object(patch).to_string())
    }
}

/// The Ready panel; the same as `runtime.ui` in plugin.json.
fn declarations() -> Declarations {
    let nodes = vec![
        Node { widget: Widget::Group(vec![1, 2, 3]) },
        Node { widget: Widget::Toolbar(BUTTONS.iter().map(|(label, icon, entry)| ButtonSpec { label: (*label).into(), icon: icon.map(Into::into), entry: (*entry).into() }).collect()) },
        Node { widget: Widget::Table(TableSpec {
            bind: "/summary".into(),
            row_id: "id".into(),
            columns: vec![Column { key: "line".into(), label: "Your lattice is ready".into(), unit: None }],
            select: SelectionMode::None,
            on_select: None,
            on_edit: None,
        }) },
        Node { widget: Widget::Text(NOTE.into()) },
    ];
    Declarations {
        ui_version: 1,
        panels: vec![PanelSpec { id: PANEL.into(), title: "Ready".into(), zones: vec![DockZone::Right, DockZone::Left, DockZone::Bottom], layout: Layout { root: 0, nodes } }],
        workspaces: vec![],
    }
}
impl exports::craft::plugin::ui_provider::Guest for Plugin {
    fn describe() -> Declarations { declarations() }
    fn on_event(_event: UiEvent) -> Result<(), PluginError> { Ok(()) }
    fn on_enter(_workspace: String) -> Result<(), PluginError> { Ok(()) }
    fn on_exit(_workspace: String) -> Result<(), PluginError> { Ok(()) }
}
export!(Plugin);
