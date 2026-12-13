# Dwell — Future Plans

Ideas that are **out of scope for the current implementation** (`IMPLEMENTATION_PLAN.md`
Phases 0–17). Nothing here is part of the architecture until it is promoted: promoting an item
means an ADR, an update to `ARCHITECTURE.md`, and a phase in the implementation plan.

Each entry notes what the current architecture already does to keep the option open.

---



## Flood light off the main thread (PR #482, closed 2026-11-17; owner: "Close, saving info for possible future optimization if needed")

Draft, 2026-11-10, branch `claude/flood-light-off-main` (kept on GitHub). Built: `dwell_world::light::LightRegion`, one
chunk's flood light from the chunk and a 15-cell apron alone (no `LightMap` state), exact against `LightMap::padded` on
both faces (tunnels, caves, lamps, torches, the midplane; the tests fail with a 4-cell apron or the sky input ignored).
Native timing per chunk: `LightMap::load` on the main thread 1.56 ms; `LightRegion::gather` 0.74 ms;
`LightRegion::light` (the worker's share) 1.68 ms. Left to do: a per-column sky index on the main thread; the remesh
sets without the map's `take_changed`; the job payload (a 62³ region is ~476 KB; send the 27 chunks or the apron); the
other light readers (character light, water, nearby lights) reading light returned with the mesh; then the bench before
and after. Revisit if a profile of flight or loading shows the light's load among the main thread's top costs.

## Moisture recovery in the rain march (from #976; dropped from 0.73, owner 2026-11-17)

Built and kept as data, off: `climate.json` `rain.recoverM` (m; 0 = off). Over land the marching air takes moisture
back, `m + (1 − m) × step / recoverM` (`biomemap::rainfall`), as a continent's plants and lakes give it back. #976 set
60 km, for real-scale continents thousands of km across. On today's faces (~30 km centre to edge) it made inland
ground wetter and shrank the arid country: in the 0.73 tests mesa country fell under its 0.5 % share on a temperate
face and a seed-1 volcano's foot broke 0.47 (main 0.15; `realistic_cones`). The owner: "drop it but record it
somewhere for historical and possible future look again." Look again if the world grows toward real scale (#976's
real-km plates): set `recoverM`, then run `realistic_cones`, `realistic_mesa_presence` and `realistic_mesa_lakes`.

## Rivers filling the lower land beside them (owner, 2026-10-27)

*"Rivers should fill adjacent 'lower' valleys, creating wider rivers/lakes/pools."* Today a river's
water stays in its channel and the generator raises a levee where the land beside it is lower than
the water (WORLD_GENERATION.md §4, generator 25). Instead the water would spread over that land at
the river's level: wider stretches, backwaters and pools along the river. It needs a design pass
before building (questions for the owner first): how far the water may spread, whether it is decided
on the world map (a flood of each river's level over its cells, like the lakes) or per column, how it
stays a pure function of the chunk, and how the LOD shows it. A new compatibility line when built.

## Friend-world host migration

**Today:** a friend world lives only while its host plays; when the host leaves, the session ends
(ADR 0009).

**Idea:** when the host leaves, hand the world to another participant (or to a dedicated server)
so the session continues.

**What keeps it open:** a world is a single redb file (ADR 0006, ADR 0028 §8) and the integrated server is the
same sim core on every client, so a snapshot can be transferred and resumed. Would need: a
consistent mid-session snapshot, transfer to the new host, re-signaling all guests through the
master server, and rules for who becomes host.

## Cloud-hosted worlds (paid)

**Idea:** a paid feature that stores a world in the cloud so players can "join" it anytime, even
when its owner is offline — the world is started on demand on managed infrastructure when someone
joins and shut down when empty.

**What keeps it open:**
- World = one redb file (ADR 0006, ADR 0028 §8) → store it in object storage or a cloud database.
- The dedicated server ships as a Docker image (ADR 0003) → run it on demand on a container
  platform that supports UDP.
- The master server already lists servers and resolves join codes (ADR 0003) → it can start a
  cloud world and return its address when a player joins.
- Accounts (ADR 0004, later layer) → ownership, billing, and access control.

Would need: accounts, billing, a world store, an on-demand server orchestrator, idle shutdown, and
import/export between cloud, dedicated, and friend worlds. This is also the natural home for any
"official" hosting tier.

## Own subdomain for the web client

**Today:** the client is served at `https://dropkickarcade.com/dwell/` (ADR 0005), sharing an
origin with other dropkickarcade.com games.

**Idea:** move to `https://dwell.dropkickarcade.com/` to isolate storage and keys — ideally before
passkey-based accounts ship. Needs a one-time data-migration flow using world and device-key
export/import.

## Trusted hostnames for player servers

**Idea:** the master server issues stable hostnames with publicly trusted certificates to
registered dedicated servers (e.g. `<id>.servers.dropkickarcade.com`, ACME DNS-01 on the zone).

**Why it's optional:** reachability no longer depends on it (ADR 0008: WebRTC fallback with DTLS
fingerprints). It would only add stable, human-readable addresses. Needs programmatic DNS.

## Sun and moon moving separately (sky phase 2)

**Today:** the sky is one sphere whose frame (day zenith, sun, moon) turns as a unit, client-side
only (`dwell-look` `sky_frame.rs`).

**Idea:** the sun and the moon move separately, with the gradient weighted toward each; the
meshers' baked face shading (warm tops, cool sides, blue undersides) moves into the shader so it
follows the light; and the angle comes from the server's tick, so every player shares it.

## World upgrades across app versions

**Today (built):** a world records the app version that saved it and opens in builds of the same
compatibility line — that version or a later compatible one ([`RELEASES.md`](./RELEASES.md) §6) —
and, since 0.49.2, in a newer line after a warning, as itself or a copy, its unexplored land on the
newer terrain (ADR 0061). What remains of the idea is real migration: aliases and upgrade rules
for renamed or removed blocks, and blending terrain at the border.

**Idea:** let a world move forward across a breaking change, to a newer compatibility line — upgrade its file (block-registry aliases and
upgrade rules, and a placeholder that keeps unknown block states, all deferred from Phase 8), and
decide what happens to terrain generated by an older generator (keep generated chunks as saved,
regenerate untouched areas, or blend at the border).

**What keeps it open:** the world file records both versions (created, last opened); the block
registry stores states as strings (Phase 8); generator versions are recorded per
world; the newest build of every line in use stays published, so a world can always be opened.


## Baked physics for big explosions and interactions (owner, 2026-11-07)

Owner: "can we precalculate what the physics forces would do ahead of time? Let's say we had a really
big bomb … like how 3D animation slowly renders out something then don't run the physics for it,
just play it out?" — recorded as a future possibility for big explosions or physics interactions.

A blast's pieces today are all live Rapier bodies (at most `limits.maxPieces`, 1200; the M1 Air cost
profile in `docs/DEV_TOOLS.md`: physics 94–236 ms/s and terrain collision 45–149 ms/s of server time
while they fly). Player-shaped terrain means a blast can't be baked before its charge is placed, but
these versions fit:

1. **Analytic flight:** a piece with nothing in its way follows a parabola. At the blast the server
   traces each arc against the terrain, finds where and when it lands, plays the flight without physics
   and deposits the block there as rubble; only pieces that meet a player, a body or each other become
   live bodies. Probably the biggest win.
2. **Bake during the fuse:** simulate the blast faster than real time on a spare thread while the fuse
   burns (~3 s), then stream the recording; clients only play it back. A change in the area before the
   blast (a player walking in, a block placed) re-bakes or falls back to live physics.
3. **Show-only debris:** small fragments and chips generated on each client from a shared seed and drawn
   as particles: no server physics, nothing on the wire; only real blocks are bodies.
4. **Pre-baked set pieces:** a designed collapse fully baked ahead, as films do; not for player bombs.

Open questions for the owner before an ADR: whether landed pieces may deposit as rubble rather than
tumbling to rest; how a playing piece reacts mid-flight (hand back to live physics, or not at all); the
size of blast it should allow past today's piece cap; and whether it applies to other mass physics
(collapses, felled trees, falling ceilings). 1 and 3 together would let blasts grow far past the cap
at a fraction of the cost; the first step would be prototyping 1 on the yellow blast and measuring
server time before and after.

## Stair-step shading on the big map (owner, 2026-11-09)

"Save trying the MC way later on." Minecraft's map shades each pixel light, normal or dark by its
height compared with its north neighbour's (higher: light; lower: dark), so slopes and terraces read
at a glance. The big map's tiles already reach `shade_grid` (`dwell_game::minimap`) inside a
one-cell border of their neighbours' cells, so it would be a rule there with its three factors as
data in `shared/ui/map.json` (beside `heightTint`), "north" taken face-locally (+z, up the screen on
both faces). Not now: 0.50.61 shows block colours lightly tinted by height (ADR 0068).

## Sharing saved structures between players (owner, 2026-11-11)

"Structures are per player, eventually shareable (add to roadmap)." Today the library is per player
per device (STRUCTURES.md §9), moved only by export and import. Later: send a structure to another
player in the same world, a server's shared library, or a published catalogue. Open questions: who
may publish, size and rate limits on the wire, moderation, and whether a shared structure is
pinned to a build's block registry (names, as the format already is) or carried with it.

## Volcanoes greening over time (owner, 2026-11-13)

"By slowly gain, we can make that a system eventually, but as part of terrain generation." Today a dormant volcano's
soil, grass and trees are set once at terrain generation from its weathering age (docs/proposals/VOLCANOES.md §6.7).
Later: a live system where cover spreads over the cones as the world's time passes.

## Natural terrain falling when cut off from bedrock (owner, 2026-11-25; tabled)

Owner, while settling the distance marks for placed blocks (WORK_QUEUE first pass 3a): "could we use the distance (to
indicate distance to bedrock) baked into blocks to make natural terrain also fall when not connected to bedrock?
Thoughts? Efficiency concerns? At setup time or runtime?", then "Let's put it as a theoretical follow or tabled".
What 3a builds: placed or changed blocks keep a distance to as-generated ground; natural terrain anchors and never falls
(sand as today). The extension, as discussed:
- **Not at generation.** A natural cell's distance depends on chunks below and beside it that may not exist yet
  (chunks generate lazily), and storing one per solid cell of the world costs every saved and streamed chunk for
  ground nobody digs.
- **Lazily at runtime.** Natural cells read as "deep, anchored" until an edit nears them; then a local distance field
  is built round the edit, a removal propagated as the flood light's is (unlight, then refill from what still has
  support), toward the midplane on both faces, with anything past a depth or radius counted anchored so one dig never
  walks a mountain.
- **Risks.** Undercut cliffs could cut off millions of cells: natural masses need a cap or to break into rubble
  (unlike player builds, which fall whole). The generator's arches, overhangs and noise leave thinly or un-connected
  ground that would fall at the first dig nearby (anchored until an edit actually cuts it, or generation guarantees
  connection). A big collapse also means a big water, light and far-terrain update.
Revisit once the placed blocks' distance marks have been measured in play.

## The vision: a living world (owner, 2026-12-13)

A world starts dead and the systems in it bring it alive, in nature's order: water first, life following it.

- **Day one:** bare land, rock and soil as generated, the seas full; inland dry and lifeless. No springs, no plants.
- **Weather is the water's source:** storms drift over the climate map with the wind, raining where it's mild and
  snowing where it's cold; snow piles up and melts. It runs everywhere, always, as the far water does.
- **The ground soaks up rain:** soil holds it up to what its material can (sand little, loam more, rock none) and
  dries over days; only what it can't hold runs off into streams and rivers. Moist ground is ground that *can*
  grow plants: it raises a patch's ability to grow, and only moisture that lasts long enough before drying lets a
  plant take hold.
- **Life follows the water:** grass and plants sprout where water reaches and stays; trees come later where plants
  have made soil. Trees in ground too dry or too wet die, fall over under water, their leaves rot quickly, their
  trunks eventually disappear.
- **Water shapes the land:** rivers erode their bends; big fast floods wash away trees, buildings and ground.
- **People use the water:** diverted water irrigates farmland; water wheels drive crafts such as milling.
- **The pace:** water at real speed; weather, snowmelt and life on the game clock (grass in in-game days, trees in
  in-game years). Rain is generous at first so rivers appear within an hour of play.

The first steps are designed in [proposals/LIVING_WORLD.md](proposals/LIVING_WORLD.md) (release 1: weather and
water; release 2: life sprouting; release 3: trees dying by water); 0.79's far water carries the rivers.

### The systems' shape: pure data, drawn by views (owner, 2026-12-13)

"Here's an ideal. If we can make our simulation systems pure data-based systems with visual representations we
should more easily be able to run them separately and optimize them." Each simulation is its state as data and its
rules over that data, stepping on its own (headless, on its own thread or worker, measured and optimized alone);
what the player sees is a view that reads that state, never the state itself. The far water, the water grid behind
its host (ADR 0062), the lava field and the ecology's day step are close to it; what isn't yet: the near water's
truth also lives in the water blocks it draws and reads back, and trees and grass exist only as blocks placed by
the generator. The living world's new systems (weather, snowpack, soil moisture, later growth) start in this shape.

### World settings for simulation speeds (owner, 2026-12-13)

"I do like the idea of having world settings for simulation speeds add that as a future item." A world's own speeds
for its simulations (water, weather, growth, decay), set in the New world form and kept with the world, so one world
can come alive in an evening and another over months. Not designed yet.

## Water and life: the living system (owner, 2026-12-13)

"Our goal is definitely that living system: Rivers and rain make grass, plants, and trees grow. Trees in dry or too wet
areas die, fall over under water, leaves decay even faster, trunks eventually disappear entirely. Water erodes river
curves, big fast floods wash away trees, buildings, ground, etc., diverted water can be used for irrigation for
farmland, water wheels can be used to power other crafts like milling, this is the vision and we're incrementally
working towards it."

The order is nature's: the water comes first and life follows it (0.79's springs and far water are the start; today's
trees are still placed before the water, the order reversed). Each piece becomes a design, asked one question at a
time, when the owner picks it: vegetation that grows, dies and decays by water; erosion of river beds and bends;
floods that carry things away; irrigation; water wheels and the crafts they drive.

**The start (owner, 2026-12-13):** "I think what I want is a "initial dead world" to start and then have it evolve from
the systems in place. Springs are a real thing but we're not using them realistically. We should be using weather
systems to drive snow, snow melt, and rain to be the source of the water."

