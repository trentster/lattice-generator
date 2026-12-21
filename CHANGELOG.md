# Changelog

## 1.0.1
- Cleaner pictures on the Workshop page. The plugin itself is unchanged.

## 1.0.0
The first release. Turn a plain shape into a lattice or grille you can 3D print.
- **8 patterns:** Voronoi, Gyroid, Schwarz P, Diamond, I-WP, round holes, squares and honeycomb.
- **8 shapes:** pipes, pots, tapered pipes, open and hollow boxes, blocks and plates, cylinders and cones. Your outside size stays exactly as you drew it.
- **Made to print:** set the thinnest wall your printer or print service can make, and every strand, gap and join is at least that thick. It cuts the pattern so it holds together in one piece, or tells you what to change.
- **Auto sizes** that suit your shape, or type your own. Solid top and bottom, or lattice right to the edge.
- Shows the file size before you build. Export as 3MF or STL.
- Since 0.9.7: the Ready panel opens tall enough to show every row.

## 0.9.7
- The Ready panel shows your shape and its wall on two rows, rounded as in the form, so a long name is no longer cut off.

## 0.9.6
- **One minimum for everything.** Every pattern now checks your shape's wall and floor, the solid ends and the plain edge against **Lattice min. wall**, not only the lattice itself.
- **Gap between holes** and **Strand thickness** are **Auto** or **Custom**. Auto is twice the minimum: 1.6 mm unless you change it, so raising the minimum never leaves them too thin.
- Round a pipe, the gaps between holes are measured inside, where they're thinnest. Before, a thick pipe could have gaps far under the size asked for on the inside.
- **Flat plates** (a plate, tile or disc) get no solid top or bottom, so the pattern shows on both faces. Before, a thin plate was refused on the usual settings. Big plates build several times faster.
- **Clearer messages.** Every refusal says what's wrong, then what to change. A custom cell size that won't hold together says to set Auto when Auto would work.
- **Warnings in the form** before you build: a wall or floor under the minimum, solid ends too thin or too thick, a plain edge too thin.
- **Place lattice** checks that your shape hasn't changed since you built, and that you're in the same design. Clicking it twice no longer places it twice.
- A wall that measures 0.797 mm no longer counts as under a 0.8 mm minimum.
- Fixed: on a steeply tapered pot, Voronoi with thin strands could leave a small hole in the mesh where the pattern wraps round. The seam now follows the curve of the pattern exactly.
- In a thin wall, I-WP's Auto size says "About", as it may build smaller.
- The powder warning only shows when gaps really are small, and now says resin or powder. "For JLCPCB" is now "Big file: save as 3MF".

## 0.9.5
- Fixed: in a thin wall, strands could be joined by webs too thin to print. The slicer skipped them, and the lattice came out as loose strands. It now cuts the pattern where the joins are thickest.
- **Lattice min. wall**: the thinnest wall your printer or print service can make, 0.8 mm unless you change it. Strands, joins and the gaps between holes are at least this thick; if your shape can't give that, it says what to change.
- **Lattice thickness** is **Auto** or **Custom**. Auto is twice the minimum: 1.6 mm, as before.
- All four walls of a hollow box cut the pattern alike, so thin boxes hold together as well as pipes do.

## 0.9.4
- **Preset** at the top of the form: **Default**, or **Last used** for the settings of the last lattice you built. The form now opens on Default, so **Restore defaults** really does bring the defaults back.
- **Cell size** and **Hole size** are **Auto** or **Custom**. No number changes by itself when you click a shape.
- **Lattice thickness** starts at 1.6 mm, four passes of a 0.4 mm nozzle, instead of 1.5 mm.
- A cleaner form: shorter notes that stay on one line, and warnings only when something needs changing.
- Fixed: small marks on flat tops and bottoms, from triangles folded over in the flat face.
- Fixed: most of the short black dashes where strands meet. The surface there is cleaner in the exported file too.

## 0.9.3
- Fixed: in a thin wall, strands could come out joined only by the solid ring or floor, like the teeth of a comb. The lattice now has to hold together by itself, without its solid ends.

## 0.9.2
- Fixed: the form lost its notes and suggested sizes, and showed "This plugin used all 10,000,000 fuel allowed". The file size estimate took too much work; it's now looked up.
- **Detail** and the file size sit with the pattern's other settings, not under **Ends**.
- A note says which way plain holes run through a solid shape.
- The install screen says to pick a folder first.

## 0.9.1
- **Smoother curves.** Gyroid, Schwarz P, Diamond and I-WP follow their true surface to about 0.01 mm. Before, the tight corners of some openings were cut off by up to 0.36 mm, so they printed as straight edges.
- **Detail** is now Draft, Smooth and Extra fine. Smooth is the usual choice; Draft is about what earlier versions made.
- The form shows about how big the file will be before you build.
- Very big lattices stay within JLCPCB's 100 MB for an STL: they're made as smooth as that allows, and the panel says when that's less than usual.

## 0.9.0
Release candidate.
- **Change settings** is gone from the Ready panel: SolidCraft could get stuck on "The design changed" when the form opened from there. Click **Lattice** again instead; it remembers your settings.
- The folder it asks for is now called **lattice-files**, so it's clear what it's for. Updating from an earlier version asks you to choose the folder again.

## 0.5.0
Voronoi on pipes, pots and boxes, with hole size, strand thickness and Shuffle; "Wall thickness" is now "Lattice thickness"; the wall found is shown for boxes and tapered shapes too; far fewer stray black lines on curved surfaces (SolidCraft draws a line where two triangles turn 30 degrees, so `tidy.rs` re-splits and eases the sharp ones).

## 0.4.0
Hollow boxes; pots and boxes with a floor at either end; round holes, squares and honeycomb with an exact hole size, whole holes only; Change settings and Cancel in the panel; only the settings that matter are shown. Needs SolidCraft 0.67.

## 0.3.0
Tapered pipes (lampshades) and solid cones with flat ends. On a tapered pipe the pattern wraps round with no seam and its cells shrink evenly toward the narrow end.

## 0.2.0
Suggests a cell size for the body; limit raised from 1.9 to 4 million triangles; never hands over loose pieces (moves the cut until the lattice joins, or says what to change); pattern pictures; "Build lattice" then "Place lattice"; file sizes as STL and 3MF. One click isn't possible on SolidCraft 0.60.2 to 0.67: a run can't insert a file it wrote.

## 0.1.0
Pick your own block, pipe or solid cylinder; four patterns; cell size, wall, detail, solid ends; one ribbon button with an icon; a Ready panel whose button adds the lattice (no form opened by another form: that got stuck on 0.60.2); triangle facing worked out in grid steps, exact on squashed cells.

## 0.0.3
Make and insert are two entries. SolidCraft stages a run's file writes and publishes them only after the run succeeds, so one run cannot insert what it wrote.

## 0.0.2
One-plugin route, slice-and-stamp mesher, split glTF writer.

## 0.0.1
Fidget feasibility prototype (lattice-proto-src-v1.zip).
