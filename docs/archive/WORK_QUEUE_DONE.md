# Work queue: done

The Done list of [`WORK_QUEUE.md`](../WORK_QUEUE.md), moved here whole (2026-12-03).

- **Treetops missing below the camera 25-40 m over a forest (BUGS.md #162; brief 2026-11-13: "first confirm with a
  real flight"; "a tree straight below at 25-80 m is always drawn"; also "add to `__dwell.state()` the current grid's
  LOD stats (not home's) when on another grid"):** the LOD walk stopped at a coarse section the terrain calls empty
  but the trees reach into; it now walks through to the streamed chunks around the camera. `__dwell.state().lod` is
  the grid's LOD's on another grid. The crowns' missing floor shadow was mostly the same missing crowns.

- **Placing against a ramp's downhill side, and a held Place by the clock (BUGS.md #23, #30; brief 2026-11-13:
  "aim at the sloped face and the placed block goes into the cell the face points into (by the face's real
  normal)"; "make it time-based … a rate from data, accumulated per tick, not one per rendered frame"):** a slope's
  lower half places past its low edge, its upper half on top (`slope_side`, ITEMS.md §3); a held stroke builds a
  piece every `buildModes.repeatS` (0.05 s) at any frame rate, only a tower waiting for each answer (ITEMS.md §5).
  Open: the split point on a slope and the rate (20 a second; it was 60 at 60 fps) are for the owner to tune; under
  the software renderer the spec's tower tests still fall a piece short, as on main (BUGS.md #30, the tower part).

- **Underwater audio (owner 2026-11-12: "swimming underwater sounds like swimming on the water surface, when
  underwater sounds should be muffled, high pass filter maybe?"; and "Swimming in the surface is too loud and high
  even then, like a kid learning to swim splashing."):** BUGS.md #104. Strokes by the head's depth (a soft, deep
  `swim_under` with the head under, a calm, filtered `swim` at the surface, one a second); the world's buses muffled
  by a low-pass with the eye under water, eased at the crossing, plus an underwater bed; all data (AUDIO.md §3a). The
  listening check is the owner's.

- **Tall grass steps (owner 2026-11-12: "Walking through tall grass is really loud and obnoxious. Bad sound effect for
  it I think, it's also playing really fast. ... the feet are moving really fast, way faster than normal legs
  step/walk. And there's an occasional crackly sound too, are there 3 SFX playing while walking on grass?"; brief: one
  footstep per step plus at most a soft brush, never per tick or per cell, a voice limit per sound, the walk/sprint
  clip at ground speed ÷ stride, ~1.8–2 steps a second):** BUGS.md #103. A rustle on each footstep only (data
  `brush`), a softer `leaf_brush`, per-sound `voices`/`minGapS`, strides walk 2.5 m / run 2.8 m and the gait clips
  two strides a loop. The listening and the look on a GPU are the owner's.

- **dwell-mesh's face-B parity test green (owner's brief 2026-11-12: "a_chunk_meshes_the_same_face_local_on_either_face::b
  fails on main (\"cutout plants\"), reported by two sessions … fix the cause at the source so face B's plants are face
  A's mirror … keep the density setting's behaviour"):** BUGS.md #98. Not the Tall grass density (6578783: cleared,
  the test failed before it, and `plant_kept` hashes world cells only for a 0–100 % thinning); a leaf card's packed
  normal drifted a grid step on face B's mirror. The packing's grid is now even, so face B's cards are face A's
  mirror to the bit.

- **Main's tests green again (owner 2026-11-12: "make main's tests green again (tests/fixes only)"):**
  four stale expectations, no code bugs. `checks.ts`'s areas lacked `shared/look/bloom.mjs` (render) and
  `src/theater/` (ui); the textures test's known palette deviations gained obsidian's near-black shadow
  and lava's self-lit top (the lava look); the client NPC test expected four colour parts, five since
  the hat got its own (8a5f8a1). `hosting.test.ts` and `hostPanel.test.ts` failed only without the
  wasm package (`npm run build:wasm`).
  **Still red, found along the way (not fixed here):** `dwell-client`'s
  `game_local.rs` `a_long_trip_over_the_terrain_keeps_the_near_ring_at_full_detail` (BUGS #54's test): a
  near chunk waits 277 frames (bar 120) at frame 4619, chunk (63, 14, 224); deterministic, and the same at
  every commit back to 588e896, so older than this checkout's recent history; needs its own look.

- **Axe swing directions and animation tools (owner 2026-11-11: "The axe animations are still trash.
  They don't swing in the right direction at all. Make yourself some tools to properly observe
  animations"):** the clip probe (`cargo run -p dwell-client --example clip_probe`, DEV_TOOLS.md "Clip
  probe and clip strip": a clip's points over time through the game's own posing, in first person,
  top, side, front and third-person views, as a table, CSV or an SVG panel sheet) showed the level
  strike going bottom → top and left → right on screen and both wind-ups taking the head behind the
  eye. The arms' chop clips were refitted to head targets (level right → left, vertical top → bottom,
  through the crosshair at contact) and the body got its own chop clips; pinned by
  `clip_probe::chop_swing_tests` (red on the old clips, both faces in the world). The bench's
  `clip-strip` step (K frames of one swing from first person and two third-person cameras, one
  contact sheet) is for the local browser check, not run yet. Outstanding: that browser check; remote
  players still see a `break` (the wire's swing byte has no chop kind).
- **"Starting the graphics" frozen (BUGS.md #71):** not a main-thread task: on a cold Metal shader
  cache the GPU process compiled the renderer's 38 pipelines for ~9 s with the page painting no frame.
  Now the compile is its own stage (`shaders`), the pipelines are lazy (`render/pipeline.rs`) and
  warmed one a frame behind a queue fence while the loading screen is up, tiers that are off never
  built: the longest no-paint gap after `create` 9.0 s → 0.68 s, playing 15.1–15.6 → 14.1 s cold.
- **Starter world on iPhone (P0, 0.52.68, BUGS.md #70):** the tab reloaded while loading the terrain.
  Every generator of a many-biome world built its own whole-map biome grids (20 sets in a job worker);
  now one per map and process (`terrain::shared_biomes`), and the LOD coarsens by its overshoot so a
  phone's loading view fits its 96 MB within seconds. Bench (`memory-phone --touch`): starter 1,467 →
  850 MB at load, default 746 → 676. Owner to check on the iPhone 17. Then (pending release) the grids
  shrunk exactly: stored by their exceptions over the sea (`grid::SparseGrid`), the drainage's height
  copy read from the world map, scratch dropped early: 53.6 → 15.9 MB a process natively
  (`tests/starter_memory.rs`, with the starter's terrain pinned bit for bit). Left: re-measure the page
  on the bench; one copy per process remains. The pin was re-recorded 2026-11-11: it had been taken on code from
  before the steppe's `undergrowth` 1 → 0.75, so it failed on main (stale, not a float difference: with
  the steppe at 1 the old hashes match).

- **Terrain leftovers, round 1** (0.52.66): arches from erosion-grown fins (a biome's `arches.fins`, the
  fin rule in T4's cut-back; sites slide to a fin within 12 m) and arches in a chosen rock
  (`arches.rock`); the starter's mesa 1 arch / 15 overhangs → 10 / 6 (12 km square, face A). The mesa's
  red layers at height: `dwell:red_sandstone` as sandstone's face and cap, and a biome's own stack shows
  its bed on walls and standing tops at any height (grey band stone over ~700 m before; ~64 % → ≥ 85 %
  of high mesa tops show the beds). Not yet seen in game (no screenshots this round).

- **Starter world** (0.52.54, WORLD_GENERATION.md): `test:starter`, a candidate default from the
  systemic terrain layers and eleven biome presets placed by climate, for the owner to react to at
  `?worldgen=test:starter`; fixture worlds may carry their own biomes. Left: in-game screenshots of the
  tour, per-cone heights for the arc, palms. Next: the leaves (item 5). 0.52.63 (leftovers round 1): the biome
  balance (broadleaf up, boreal and steppe down), the pick's `sharpen` (less mesa/badlands speckle), the
  boreal spot's pines, the arc's cones falling off (`arcDecay`), Chisel's "Open
  starter world", the tour printing a mesa spot (its strongest sample), a
  biome's `decorations` read. 0.52.64 (round 2): the New world form's **World** (Default, or a world
  file offered as data, `newWorld`: Starter), recorded as the world's `worldgen` so it reopens and guests
  get it; a world's `cliffs` (the terrain volume's strength, 0 none) and the starter without cliffs (seen
  in game at 1, 0.5 and 0 at the steppe and the broadleaf spots: stone and dirt walls across the forest at
  1 and 0.5 alike; off, the hillsides read as grassy slopes with oaks); the tour spots looked at in game
  (the volcano view from 15 km east, facing west: the cone fills the view over red badlands, a black
  vertical seam on it; the wetland spot is a grassy slope with no water in view: the river is ~150 m
  off; the mesa spot stands on red ground under a grey stone ridge). Left: a wetland tour spot by its
  water, a mesa spot that reads as a mesa, the page stalling on a fresh load at a far spot when a long
  script waits on it (twice; a new tab loaded), spacing per biome, players' structures as sources, the
  in-game editor, the textures tab extras. 0.52.65 (round 3, the section's last): spacing per biome
  (a biome's `spacing`: placement → blocks, the anchor's biome's; default unchanged); the tour prints a
  wetland spot by its water (`at=-14900.5,36,-20300.5`: a wide grassy plain with oaks under the range; the
  water lies behind, the look can't be turned by link) and a mesa spot under 700 m with walls (`at=
  14500.5,668,400.5`: inside a red canyon, a wall fills the view; higher mesa columns show the grey
  province rock, not the red stack); the volcano's dark column narrowed (BUGS.md #69: in the LOD, not a
  skirt, not a height spike). **The biome section is done** except, for the owner's design input: the
  in-game Chisel editor; the textures tab extras (new materials and blocks by data, water and sky
  colours, item and model textures); players' saved structures as placement sources (plan in ADR 0074);
  BUGS.md #69.

- **LOD bugs** (leftovers section 3, after 0.52.92): BUGS.md #68 fixed — the holes round the tall peak's
  crater were the renderer's far pass clipping terrain over a fixed 1024 m top from above it
  (`far_pass_near`, `drawn_top`); `?loddebug=levels` tints sections by level. #69 narrowed to the
  distant shadows (gone with `?lodshadows=off`; a world-fixed streak along the low sun on the cone's
  z, not the sweep's max mips; suspect a thin caster on that line); still open.

- **Underwater at night** (0.52.53, WATER_RENDERING.md §16.1): Snell's window shows the sky pass's own
  sky (one function: the stars, the moon, the sun, the clouds), no white-cyan glow over it, fewer cells;
  the water seen from inside takes the moonlight's grey as the scene above does. Owner, 2026-11-11:
  "Check the underwater update at night, and you should be looking from just outside the water up
  compared to just under the water up, because that's the mismatch."
- **Underwater surface** (0.52.49): Snell's window as data (`underwater.json` `window`), the refracted
  sky, the sun and moon discs, glow by the sky's light; total internal reflection outside it. Not yet
  seen in frame: the night moon disc and the sunset sun disc from below. Owner, 2026-11-11: "We need to
  make underwater surface layer look transparent like the surface and look more accurate to what light
  is shining down."
- **Creative breaking fix** (0.52.51): in creative anything but a tool breaks every block in one hit
  (predicted); a tool keeps its hits; adventure unchanged.
- **Tree Growth prototype** (0.52.50, and the owner's later edits in 0.52.52): oak, pine and palm as
  data, saplings growing in height, trunk width and crown together; a 1.8 m player for scale, seed
  variety in height, crown and tint, and block-grid palms as the default (a toggle shows the free
  lean).
- **Tool grip** (0.52.52): the hand's grip as data (props.json `hand`: the fist's centre and grip axis
  in the hand bone's frame), each tool's handle axis measured from its GLB (`handle`), the handle laid
  through the fist and rolled by data (`hold.roll`); the lean toward the crosshair is the hand's pose
  (the `tool` hold); full size. The stone pickaxe and the wooden shovel wear like the stone axe (32
  hits; creative doesn't wear, metal tools are unlimited).
