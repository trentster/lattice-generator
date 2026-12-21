# Decisions

## What it is
- Decorative first: lampshades, planters, grilles, metal showpieces. Not a strength or infill tool, and it says so.
- Output is a mesh (STL, 3MF), not STEP: a lattice has too many faces for an exact solid to be useful.

## Two steps
- SolidCraft releases a run's files only once the run has succeeded, so one run can't insert the mesh it wrote (true on 0.60.2 to 0.67). `lattice` builds and writes, the Ready panel's button runs `add`.
- `files.write_file` takes at most 1 MiB, so the mesh is one glTF with several `.bin` pieces of one material, which SolidCraft joins into one body by exact vertex match. A request for a direct way is tangency-labs/solidcraft#33481.
- Nothing opens a form with `forms.open`: such a form can loop on "The design changed. Review the inputs against the current design." (seen on 0.60.2 and 0.67; cause not found).

## Organic patterns (`mesher.rs`, `tidy.rs`, `plan.rs`)
- A grid that fits the body exactly, cut into tetrahedra, with the sheet between two level sets. Cut faces are flat and exact, and every vertex is named by its grid edge, so the surface closes without welding.
- SolidCraft draws a line wherever two triangles turn 30 degrees. `tidy.rs` re-splits and eases the sharp pairs, so curves come out clean.
- `tidy::refine` then splits only the sides that cut a curve short, at points on the true surface, until none strays more than 0.01 mm (Smooth) or 0.005 mm (Extra fine). Where a cut face meets the surface at a shallow angle a plain split would fold a triangle, so thin triangles there are reshaped, split and turned in one go, or merged.
- The form's size estimate is looked up in `sizes.rs`, made by `examples/table.rs`. SolidCraft gives a form update 10 million fuel, 16 MiB and 250 ms whatever the plugin asks for, and meshing one cell takes more. `meter/` runs the form under those limits.
- A thin wall can slice a pattern into loose rings. `plan.rs` tries other cuts until the lattice is one piece, or says what to change. Solid ends and floors are left out of that check: up to 0.9.2 a ring made loose strands count as one piece. `tests/comb.rs` guards it.
- A join in the model can be a web a slicer skips. A cut is tested with half the minimum taken off every face (`Params::trim`): where the rest is still one piece, every strand is joined by at least the minimum. The cut with the thickest joins wins.

- `tidy::unfold` opens out triangles folded over in a flat face, and `tidy::polish` clears tiny ones at odds with each other where the surface runs out at a shallow angle. `tests/lines.rs` counts what SolidCraft would draw.

## The form
- It opens on Default, and Last used is a choice. Restore defaults sends the plugin exactly what opening the form does, so whatever the form opens with is what that button brings back. If SolidCraft tells plugins the two apart, it can open on the last settings again.
- Preset is a menu, not a tick box: a tick box promises something for when Build is clicked, a menu is expected to change the form at once. SolidCraft has no buttons for a plugin's form.
- Auto or Custom, so no number moves when a shape is picked.
- SolidCraft sends a field the plugin filled in with the field's own default, so the hook works out what the form really shows. A pattern changed back to Gyroid by hand after Last used can't be told from one it filled in.
- Notes are one line, 38 characters (`shape::LINE`); `meter/` checks. The rest goes in hover text.
- 1.6 mm is four passes of a 0.4 mm nozzle.
- One number says what can be made: the lattice minimum wall, 0.8 mm or two passes. It suits plastic, resin and metal alike, and print services publish it. The thickness follows from it. Not a menu of materials: limits differ between services.
- If the minimum can't be met it refuses, rather than warns: the number is a limit the person gave. One rule for every pattern: the shape's wall, its floor, the solid ends, the plain edge, the gaps and strands. Sizes measured off the shape count when they round to it (0.01 mm), as the form shows them rounded.
- The gaps and strands of the hole patterns are Auto or Custom like the lattice thickness, Auto twice the minimum, so raising the minimum never leaves them too thin.
- The form warns before Build wherever it can tell without meshing: a thin wall or floor under Body, ends too thin or too thick, a thin plain edge.
- Every refusal says what's wrong, then what to do, naming the setting as the form does. SolidCraft puts "The plugin did not run: Lattice Generator:" before it.
- A custom cell size that won't hold together, where Auto's would, says to set Auto. I-WP's Auto size can come down when it's built in a thin wall, so its note says "About".
- Place checks that it's the same design and the shape is as it was (`guest::print`), so an old lattice never goes in over a changed shape. Once placed, it can't be placed again.
- A flat plate, tile or disc (no more than a third as tall as it's wide) gets no solid top or bottom: its faces are where the lattice shows. Its cuts are judged on a patch of a few cells, with the plate's odd or even count so it's centred alike, not on the whole plate.

## Holes (`sheet.rs`, `web.rs`)
- The wall is laid flat, holes drawn on it, triangulated with constraints and raised to two faces. Whole holes only.
- Which triangles to keep is worked out by spreading from the outlines, not by testing their middles: rounding made the two sides of the seam disagree.
- Holes run straight in toward the middle, so round a pipe the material between them is thinnest inside. They're spaced for the gap there.
- Voronoi distances are true on the wall (a tapered wall is part of a flat fan), so a strand is never thinner than asked. The seam follows the web, so it never crosses a hole. On a tapered wall a cell's side is an arc, so the seam follows it in short pieces as the holes do: a straight seam let a hole bulge past it on a steep taper.
- Voronoi is for hollow bodies: holes straight through a solid block wouldn't look like a web.

## Later
- Shuffle from the panel, replacing the placed lattice. Voronoi foam in solid blocks. Any modelled shape. Solid skin with a lattice inside. Saved presets.
