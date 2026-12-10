# Proposal: a curved world from the ground, lit as a sphere

> Status: recorded 2026-12-10 from the owner's requests; nothing built; open questions for the owner (§5).
> Not architecture until an ADR adopts it. Work queue: [`WORK_QUEUE.md`](../WORK_QUEUE.md) "A curved world, lit as a
> sphere". It comes from the moon world's futures ([`FUTURE.md`](../FUTURE.md) "The terraformed moon's futures":
> "Visually curved world from ground").

## 1. The owner's requests

Owner, 2026-12-10: "For Unity there was a "curved world" shader, what would it take to make one for this game? It would
need to apply to all distant LODs (farther than high detail) at least."

Owner, 2026-12-10: "Here's an additional unusual requirement I want to apply directional lighting like from the sun as if
my world is spherical even though it's rendered on a flat plane with a curved shader. It would need to be accurate based
on the position of the sun around our moon. Document this and the previous."

As understood (restated to the owner):

1. **Curved world.** The world's data, physics and chunks stay a flat disc. Only the drawing bends: distant ground drops
   away below the eye as on a planet, at least for every LOD tier beyond high detail.
2. **Lit as a sphere.** The sun lights each place as it would at that place on a sphere: the sun's height, the light's
   direction and the day/night line differ across the world. All of it follows from where the sun stands around the
   moon (the celestial model, [`DAY_NIGHT.md`](../DAY_NIGHT.md) §14), not one sun direction for the whole world.

**Owner should see:**
- From the ground, and more from a peak or in flight, the far terrain curves down to a horizon below eye level, with no
  seam, step or pop where the near chunks hand over to the LOD.
- At sunrise and sunset, the far land on the sun's side is lit while land farther away is still (or already) dark: the
  terminator line crosses the terrain.
- A place far from the player sees the sun at a different height from the player's own place, as that place's position
  on the sphere says.

## 2. The curved world (the vertex bend)

**Why it's cheap here.** Every vertex shader already builds a camera-relative position `rel` and draws
`frame.view_proj * vec4f(rel, 1.0)` (e.g. `terrain_vs`, `crates/dwell-client/src/render/shaders.rs`). The bend is one
function applied to `rel` just before that multiply:

```
d     = length of rel's horizontal part (face-local)
drop  = max(0, d − startM)² / (2 · radiusM)
rel' = rel − face_up · drop
```

- **No seam at the handover.** The drop and its slope are continuous and start at zero, so near chunks within `startM`
  are untouched and match physics, targeting and placement exactly. Bending everything (not LOD alone) avoids a step at
  the high-detail ring. With `startM` = 0 and the real radius the near ground still moves by under a centimetre.
- **Scale at the real moon's radius** (1 737 km): about 29 m of drop at 10 km and 720 m at the disc's 50 km edge, so
  it's noticeable but not dramatic. Unity-style curved worlds usually exaggerate the radius (§5).
- **Cost:** a few ALU operations per vertex, no new pass. The far sections are fine enough: a 256 m LOD cell sags
  about 5 mm between its corners at the real radius (more with a small exaggerated radius, where coarse far cells
  would show facets).
- **Both faces:** the drop runs along the eye's face up (`FaceFrame::wgsl()` `face_up`), so face B mirrors it with no
  face code ([`BIFACIAL_WORLD.md`](../BIFACIAL_WORLD.md) §11).

**What it touches:**

1. The bend in the shared WGSL prelude, its values in the frame uniform, called by every vertex shader that sends world
   geometry to the screen: terrain, cutout, flat (LOD tops), fluid, water tiles, lines and ghosts, the shadow passes
   (`shaders.rs`), impostors, characters, skinned, flames, blasts, waterfalls, the heightfield.
2. **Shadows** bend the same way, `lod_shadows.rs` included, or far shadows slide off their casters.
3. **CPU culling** (`dwell-lod` frustum) tests unbent bounds: a section just above the view's top edge can bend down
   into view and be wrongly culled. The test lowers bounds by the drop. Sections bent below the horizon can then be
   culled too, which is a saving at range.
4. **A Rust twin of the bend**, tested against the WGSL, for everything the CPU projects to the screen: markers,
   nameplates, map pins, the spyglass cone.
5. **The sky and the rim:** with no atmosphere, space shows under the dropped horizon (right for the moon); the 50 km
   disc rim reads differently once bent.

## 3. Lighting as a sphere

Today one sun direction lights the whole world: the celestial model gives it for the home disc's centre (`Celestial::
sun_direction`, positions are offsets from the disc's centre, DAY_NIGHT.md §14), and every fragment and the shadow
cascades use it.

**The idea.** Map the flat disc onto a sphere of `radiusM`, with face A's disc centre at a reference point on the sphere
(the place where today's sky frame is exactly right). A point at face-local horizontal offset `(x, z)` from the centre
sits `|(x, z)| / radiusM` radians around the sphere, toward that offset. Its local up is today's up tilted by that angle
toward the offset. Its sun is the celestial sun expressed in that point's tilted frame:

```
θ      = |(x, z)| / radiusM                  (arc angle from the reference point)
axis   = normalize(cross(up, (x, 0, z)))      (turning toward the offset)
sun_p  = rotate(sun, axis, −θ)               (the sun as seen from the point's local frame)
```

Everything that reads the sun direction per point uses `sun_p` instead of `sun`: the diffuse term, the sky's horizon
glow and fog's in-scatter toward the sun, moonlight (the same rotation for the moon's direction), and whether the
point is in daylight at all (`sun_p.y` against the horizon). The light is computed in the point's own flat world space,
so it composes with the vertex bend (which only moves where things are drawn, not how they're lit).

**What it means in play, at the real radius.** The disc spans about 1.65° of the moon (50 km / 1 737 km), so across the
whole disc the sun's height differs by at most about 1.65°. On a 20-minute day (18° a minute) the day/night line takes
about 5 seconds to cross from the centre to the rim: visible at sunrise and sunset, from heights, as a line sweeping the
far terrain. An exaggerated radius makes it stronger (§5).

**Both faces.** Today face B's solar angle is face A's + 180° (DAY_NIGHT.md §3): the sun is over face B when it is
under face A. On the sphere that is face B's centre at the antipode of face A's. The same rotation, in face B's frame
through `FaceFrame`, gives face B's local sun. Whether the two faces stay antipodal caps or become two hemispheres of one
sphere is a question (§5).

**Where it's hard:**

- **Shadows.** A shadow map has one light direction. The near cascades use the eye's local sun (it varies by
  ~0.006° across a 200 m cascade at the real radius, which is nothing). LOD shadows across tens of kilometres would need
  the far sections shaded by `sun_p` with the shadow direction per region, or accept the eye's direction for far shadows
  (fine at the real radius; wrong with a strongly exaggerated one).
- **The player's own sky.** The sky drawn around the eye uses the eye's `sun_p`, so a player 40 km from the centre
  sees sunrise a moment earlier or later than one at the centre. Server-side things that ask "is it day?" (growth, sleep,
  later the terraformed areas' weather) would need the same per-place answer, through one shared function in
  `dwell-look` so server, client and shaders agree.
- **Baked light.** Anything baked with one sun (impostors' lighting at draw time is fine; far-tree and LOD colour maps
  are albedo, so fine) must keep shading at draw time.

## 4. Data, not constants

A `curvature` record, per world type (beside `moonworld.json`'s `atmosphere` and `gravityScale`) or in `shared/render/`:
`radiusM` (the sphere for both the bend and the light), `startM` (where the bend starts), `bend` and `sphericalLight`
on/off, generated and validated as the other look data are, with tests that pin the drop at given distances and the
local sun's elevation at given offsets and times, on both faces.

## 5. Questions for the owner

1. **Radius:** the real moon's 1 737 km (subtle bend, ~1.65° of light across the disc), or exaggerated so the curve
   and the terminator read strongly? One radius for both the bend and the light, or separate?
2. **Scope of the bend:** everything, starting past the high-detail range (recommended, no seam), or strictly the LOD
   tiers?
3. **Who owns it:** the world (saved with it, like the clock), a player's graphics setting, or both (the world's
   radius, the player's on/off)?
4. **Is the sphere real for the game rules too?** Lighting only, or also the server's day/night per place (growth,
   sleep, weather later)?
5. **The two faces on the sphere:** antipodal caps (today's + 180° rule), or two hemispheres of one sphere?
6. **The reference point:** the disc's centre at the sky frame's point (today's sun exact at the centre), or the
   player's spawn?
7. **Far shadows:** the eye's sun for all shadows (fine at the real radius), or per-region shadow directions?
8. **"From space"** (FUTURE.md's other item): needed with this, or later?
