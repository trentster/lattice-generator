# Lattice Generator

Turns a plain shape into a lattice or a grille you can 3D print, inside
[SolidCraft](https://github.com/tangency-labs/solidcraft). Model a pipe, a pot or a box, pick a
pattern, and get a lampshade, a planter or a vent cover.

![Lattice Generator: the eight patterns on different shapes](docs/workshop/cover.jpg)

## Install

1. Make an empty folder anywhere on your computer and call it `lattice-files`.
2. Download `lattice-generator-<version>.zip` from the [latest release](../../releases/latest).
3. In SolidCraft, open **File ▸ Plugins…**, click **Install plugin…** and pick the zip.
4. Next to **lattice-files**, click **Browse…** and pick the folder you made. The install button stays
   grey until you do. Then review what it asks for and approve it.

**Why a folder?** A lattice is too big for a plugin to hand straight to SolidCraft, so it goes
through this folder. It's the only folder the plugin can touch, each new lattice overwrites the
last, and you can empty it whenever you like once your lattice is placed. It uses no network.

Or, without downloading: in **File ▸ Plugins…** click **Install from URL…**, paste
`https://github.com/trentster/lattice-generator` and click **Review package**.

You need SolidCraft 0.67 or newer.

## Use

1. Model a plain shape. For a pot or a box, use **Shell** to give it a wall.
2. Click **Lattice** on the ribbon and click your shape. It tells you what it found, such as
   "Pot Ø120 × 100 mm, 3 mm wall". **Auto** sizes the pattern to suit it.
3. Pick a pattern and click **Build lattice**.

   ![The Lattice form](docs/workshop/form.jpg)
4. The **Ready** panel shows what was made and how big the file will be. Click **Place lattice**, or
   **Cancel** to leave your shape as it was.

   ![The Ready panel](docs/workshop/ready.jpg)

Placing swaps your shape for the lattice. The original is hidden, not deleted, so you can show it
again and try something else.

Your outside size, inside size and height stay exactly as you drew them.

**Preset** at the top sets where the form starts from. It opens on **Default**; **Last used** brings
back the pattern, sizes and ends of the last lattice you built. Anything you change by hand stays as
you set it. **Restore defaults** puts every setting back to Default and keeps your shape picked.

If you change your shape after building, **Place lattice** asks you to build again, so an old
lattice never goes in over a new shape.

To print it, export the lattice as 3MF or STL. 3MF is about four times smaller. If Bambu Studio
offers to simplify the model because it has over a million triangles, say no: it would blur the
pattern. Pick **Draft** under **Detail** if you want a smaller file.

## Patterns

![A Gyroid pipe straight off the printer](docs/workshop/print-gyroid.jpg)

| Pattern | Looks like | You set |
|---|---|---|
| **Voronoi** | a natural web, like a dragonfly's wing | hole size, strand thickness, Shuffle |
| **Gyroid** | flowing waves | cell size, lattice thickness |
| **Schwarz P** | bubbles joined by round portholes | cell size, lattice thickness |
| **Diamond** | a fine criss-cross | cell size, lattice thickness |
| **I-WP** | dense and woven | cell size, lattice thickness |
| **Round holes**, **Squares**, **Honeycomb** | a plain grille | hole size, gap between holes |

- **Shuffle** gives a different Voronoi layout for each number. The same number always gives the
  same layout.
- **Cell size** and **Hole size** are on **Auto**, which picks a size for your shape. Choose **Custom**
  to type your own. In a thin wall, I-WP may build with slightly smaller cells than shown, so it
  holds together.
- **Lattice min. wall** is the thinnest wall your printer or print service can make. Every strand,
  gap, solid end and floor is at least this thick, and so must your shape's wall be. Change it first
  when you print in resin or metal.
- **Lattice thickness**, **Gap between holes** and **Strand thickness** are on **Auto**: twice the
  minimum, 1.6 mm as a rule. Lattice thickness is how thick the strands are, not your shape's wall.
- **Detail** is how closely the curvy patterns follow their true curves: Draft for trying sizes, Smooth for
  most printing, Extra fine for resin and metal. The form shows how big the file will be.
- Plain holes go straight through a block the thin way, and end to end through a solid cylinder or
  cone. For holes round the sides, shell it first.
- Plain holes are exactly the size shown, and always whole. The gap stretches a little so they fit
  evenly. On a curved wall, hole sizes are measured on the outside, and gaps on the inside, where
  they're thinnest.

## Shapes

Blocks, plates, boxes, pipes, pots, cylinders and cones, straight or tapered, in any position. Ends
must be flat and walls plain: no fillets, chamfers or extra holes. Voronoi needs a hollow shape.

Under **Ends** you choose a solid top and bottom, or lattice right to the edge. A pot's floor stays
solid. A flat plate, tile or disc has no solid top or bottom, so the pattern shows on both faces.

## Printing tips

- Make strands a whole number of nozzle widths thick, so the slicer can fill them cleanly. The usual
  1.6 mm is four passes of a 0.4 mm nozzle; with a 0.6 mm nozzle, use 1.8 mm.
- The usual minimum, 0.8 mm, is two passes of a 0.4 mm nozzle. For a print service, type in the minimum
  wall thickness it gives for your material.
- I-WP needs a thicker shape than the others: a wall of 2 mm or more at the usual settings, and more
  on a tapered shape.
- Where a curved strand meets the outside of your shape, its edge tapers off. A slicer trims that
  harmlessly, but a print service's automatic check may point it out.
- A solid bottom helps a plastic print stick to the bed.
- The panel warns you when gaps are small enough to trap resin or powder.
- It's made for things that look good. It doesn't work out how strong a part is.

## Good to know

- It cuts the pattern where its strands are joined the thickest. If no cut gives joins you can print,
  it tells you what to change.
- If something can't be made, it says what's wrong and what to change. SolidCraft puts "The plugin
  did not run" in front of the message.
- You may see short dark dashes where a strand meets the outside of your shape. SolidCraft draws an
  edge only where the surface turns sharply, and there it turns about that much. They don't print.
- The lattice is a mesh, ready to print. It can't be exported as STEP or edited face by face.

## Build

You need Rust 1.97 or newer with the `wasm32-unknown-unknown` target, and
[wasm-tools](https://github.com/bytecodealliance/wasm-tools).

```sh
./build.sh                 # dist/lattice-generator/ and its zip
cargo test --release       # every mesh closed, on random shapes and settings (about two hours)
(cd meter && cargo run --release)   # the form stays within SolidCraft's limits; after build.sh
cargo run --release --example pictures out   # the shapes in the pictures above, as STL
```

Publishing a GitHub release tagged `v<version>` builds the plugin and attaches the zip to it.

## Licence

MIT
