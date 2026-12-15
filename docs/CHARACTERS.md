# Dwell — Characters and Creatures

The design of Dwell's characters: the player's first-person arms and the full body other players
see, and the first two creatures, a wolf and a deer, in the same style. Characters are made
procedurally from data: chunky parts (boxes and rounded shapes) on a small rig, painted with the
shared palette and materials of [`ART_DIRECTION.md`](./ART_DIRECTION.md). Adopted by
[ADR 0041](./adr/0041-characters.md); Phase 40 of [`IMPLEMENTATION_PLAN.md`](./IMPLEMENTATION_PLAN.md).

**Status.** The design and concept (owner, 2026-10-20): this document, the data file
(`shared/characters/characters.json`), its validator and tests, and the
[Character Lab](./prototypes/character-lab.html) prototype page. **In the game since C1
(2026-10-20, owner: *"add the player character into the game"*):** other players are drawn as the
full body, animated from their snapshots, and you see your own first-person arms holding the
hotbar's block or the brush, with the break and place swings; what each player holds and its swings
cross the network (protocol v17). §9 describes what is built and what is still to come (looks chosen
per player, foot IK on steps, the creatures). The characters themselves (their proportions, outfits,
colours and clips) are the first art direction, still prototype in scope (`ARCHITECTURE.md` §6.1):
the system is what this phase fixes, and the content grows by data.

**The owner's first review (2026-10-20)** asked for three fixes, now in: hair and hats compose (a
part can hang from another, so a hat that hides the top hair takes the fringe with it, and the
wide-brimmed hat tucks its own fringe under the brim, §4.1); the wolf's and the deer's tails are
**chains** whose segments join end to end and bend smoothly in every clip (§4.2); and the player has
a clip for every controller state, with first-person versions of the sprint, slide and jump and a
transitions preview in the Lab (§6).

## 1. The owner's answers (2026-10-20)

| Question | Answer |
| --- | --- |
| Camera | First person only. A third-person camera is out of scope for now. |
| What to make | A design doc plus a concept (art direction, palette, silhouettes, a prototype page). Building it into the game comes later. |
| How characters are made | Procedurally from data: simple chunky parts (boxes and rounded shapes) in a data file, with proportions, parts, colours and accessories such as hats, capes and backpacks. An editor or prototype page can tweak them. No external modelling tool. |
| Held in first person | The hands, holding the hotbar's block or the brush tool, with simple swings for break and place. Tools such as pickaxes come later with an item system. |
| Who | The player's first-person arms and hands; the full body other players see; a wolf and a deer ("so we can get a cohesive style together"). |
| Style | Bright, painterly storybook; readable silhouettes; chunky stylised gear; clean shaders without visual noise. The wolf lean, with pointed ears and a bushy tail, a readable predator; the deer with slender legs, antlers as a part variant and a soft palette. |
| Textures | One procedural texture generator for everything, characters included, shared with the world (ADR 0040). |

**What gets added later, by whom and with what** (CLAUDE.md's questions, answered from the brief and
recorded here for the owner to correct in §10):

- *More of the same kind*: parts, accessories, outfits (variants), held items, clips, creatures. By
  the team, in the data file, with the Character Lab (it edits parts, colours and accessories live
  and copies the JSON back). Players pick from them later (§9.4), they don't author them.
- *New kinds*: a new body plan is a new rig in data (bones and joints); a new part shape, joint
  kind or animation rule is code (§3), deliberately rare.
- *Fixed in code*: the part kinds, joint kinds, easing, layers, places and the run-time materials
  (§3). *Data*: everything else.
- *Scope*: per build (the data ships with a release, like the block registry). A player's chosen
  look is per player (§9.4).

## 1a. Design rule: humans never die (owner, 2026-11-13)

> "This is their 'defeat' animation. Humans won't die in this game (general design rule)."

A human — the player and every NPC or villager — is never killed. At 0 health it is **defeated**: it
kneels where it fell (one knee down, head bowed, a hand on the hilt of its sword planted point-down
before it; with no sword, the hand on the raised knee), the view fades, and it **stands up at the
resurrection shrine nearest where it fell**, on that face ([`SHRINES.md`](./SHRINES.md)), playing the
stand. Nothing about a human is drawn or simulated as a death: no lying body, no "You died", no
removal. A defeated human **keeps everything** it carries (owner, 2026-11-13: "Keep everything"): it
stands up at the shrine with its hotbar and inventory exactly as before. Animals still die. §11.13 has
how it is built.

## 2. Art direction for characters

The world's style ([`ART_DIRECTION.md`](./ART_DIRECTION.md)) applies unchanged: the same palette
ramps (cool shadows, warm lights), the same brush materials, the same lighting assumptions (Lambert
sun and hemisphere, ACES, fog). What is particular to characters:

- **Chunky and readable.** Big heads (a fifth of the height: the player's head is 0.34 m of 1.8 m),
  big hands and boots, thick limbs, no thin detail. Every part is a box, a rounded box, an ellipsoid,
  a cylinder, a capsule or a cone. Read the shape first: the Lab's *Silhouette check* draws
  everything in flat ink.
- **Silhouette breakers.** The torso is broken up by gear: a wide-brimmed hat, a pointed hood, a
  cape, a backpack with a bedroll, braids, a scarf, a satchel strap. Each look (variant) has one
  distinct head shape and one distinct back shape, so players tell each other apart at a distance.
- **Colour against the ground.** Clothes use the wool reds and blues, brass, linen, canvas and
  leather; never large areas of meadow or leaf green, which vanish against grass. Skin and hair
  tones are their own ramps (four each).
- **Clean shading.** A part is shaded by its material's ramp (shadow → base → light by the light's
  angle, a half-Lambert wrap), with the material's brush tile blended in at its `overlay` (skin 0.1,
  cloth 0.35–0.5, fur 0.6, metal 0.7), and a faint warm rim. No noise, no specular, no normal maps. A
  thin `ink_soft` outline (an inverted hull) keeps the silhouette crisp; it is a look option, not
  data.
- **Creatures share the proportions language.** The same chunky parts, the same big readable heads
  and paws, the same materials (`fur_wolf`, `fur_deer`, `antler`). The **wolf** is lean with a deep
  chest, a ruff and a pale bib, a long muzzle held level with its back, tall pointed ears, angled eyes
  and a bushy tail with a dark tip: a predator's silhouette (head low, forward). The **deer** stands
  tall on slender legs (lower legs 5 cm thick), with a long neck, a cream belly, throat and rump, a
  white tail flash (`deer_cream.light`), big soft ears and eyes, and antlers as an accessory (the stag
  wears them; the doe doesn't).

## 3. The vocabulary: fixed in code

The engine behind the data (CLAUDE.md, "extendable system") is small and fixed, in
`shared/characters/rig.mjs` (and later its Rust twin, §9.1):

| Kind | Values |
| --- | --- |
| Part kinds | `box`, `round_box` (`round`: 0–0.5 of the smallest side), `ellipsoid`, `cylinder`, `capsule`, `cone` (`tip`: the top radius, 0–1, 0 a point). Every kind fills its `size` box, its axis along y. |
| Joints | `ball` (x, y, z), `hinge` (one `axis`), `fixed`; optional limits in degrees per axis. |
| Easing | `linear`, `smooth` (smoothstep per segment), `spline` (Catmull-Rom through the keys; loops wrap), `step`. |
| Layers | `base` (idle, walk, trot, graze), `hold` (an arm holding an item), `action` (a swing). A higher layer replaces the bones it keys, at its weight. |
| Spaces | `body` (a clip on the full body) and `arms` (on the first-person arm chain, in view space). |
| Views | A part is drawn in `both` views, the `body` only, or the first-person `arms` only (extra detail). |
| Places | Where an accessory sits: `head`, `hair`, `face`, `neck`, `shoulders`, `back`, `back_top`, `waist`, `hands`, `wrists`, `feet`, `antlers`. One accessory per place. |
| Run-time materials | `$block`: the held block's own painted tile (the brush's tuft takes it too). |
| Hanging parts | A part's `with` names a part it hangs from; hiding that one hides it too (§4.1). |
| Chain check | A segment runs along its part's longest side, between the centres of its end caps; each meets the next within 3 cm (`CHAIN_TOLERANCE`) and turns from it by at most 60° (`CHAIN_MAX_BEND`); the first starts at its bone's pivot and on the part it grows from (§4.2). |
| Clip flags | `grounded` (a base clip stands on the ground; `false` in the air, in water, on a ladder) and `blend` (the cross-fade into it, seconds; 0.2 by default). Switching base clips cross-fades every bone either clip keys (`crossfade`). |

Conventions: metres; +y up, +z the way the character faces, +x its left; rotations are Euler XYZ in
degrees (three.js's default order), so +x pitches a bone's top toward +z and a hanging limb swings
back. Left-side names end in `_l`; a part with `"mirror": true` gets a right-side copy (`_r`) with x
negated, on the mirrored bone or socket.

## 4. The data format

One file, `shared/characters/characters.json` (`format: 1`). Materials are **names** from the shared
style (`shared/textures/materials.json` and `palette.json`): a material (`"leather"`), a ramp or
one stop of it (`"brass"`, `"leather.shadow"`), a swatch (`"ink"`), a colour slot (below) or
`$block`. Never a hex colour.

- **`rigs`**: body plans. A rig is a list of bones, root first, each `{ name, parent, joint, axis?,
  limits? }`. `biped` (16 bones: hips, chest, head, arm–forearm–hand and thigh–shin–foot per side)
  and `quadruped` (21: body, chest, neck, head, ears, a two-bone tail, three bones per leg).
- **`characters`**: each `{ name ("dwell:player"), rig, height, bones, sockets, slots, parts,
  accessories, variants, clips, firstPerson? }`.
  - `bones`: every rig bone's rest offset from its parent's pivot: the proportions. The wolf and the
    deer share a rig and differ only here and in their parts.
  - `sockets`: named attachment points `{ bone, at }` (`head_top`, `back`, `grip_r`, `antler_l`).
    Accessories and items attach to sockets, so they fit any character with those sockets.
  - `slots`: colour slots → materials (`"tunic": "cloth_wool_blue"`). Parts name a slot; a variant
    or the Lab recolours by changing the slot.
  - `parts`: `{ id, on (bone or socket), kind, size, at?, rot?, material, round?, tip?, mirror?,
    view?, with? }`. `with` names an earlier part this one hangs from (the fringe from the top hair).
  - `chains`: named chains of parts, `{ from, parts }`: the part the chain grows from and its
    segments, root first (the wolf's tail: `haunch` → `tail_base`, `tail_brush`, `tail_tip`).
  - `accessories`: the default look's accessory names; `variants`: named looks `{ label, accessories,
    slots }` (the player's *wanderer*, *ranger*, *tinker*; the deer's *stag* and *doe*).
  - `clips`: roles → clip names (`idle`, `walk`, `hold`, `break`, `place`; the wolf's `trot`, the
    deer's `graze`).
  - `firstPerson`: the arm chain (`["arm_r", "forearm_r", "hand_r"]`), its `anchor` in view space
    (metres from the eye: `[-0.47, -0.4, 0.17]`, right, down and ahead), the arms view's `fov`, and
    its clips (§5).
- **`accessories`**: `{ label, place, fits (rigs), slots (its own colour slots and defaults), hides
  (body part ids it covers), parts }`. A hat hides the hair's top; gloves hide the hands. An
  accessory's parts may paint with the wearer's slots (`hair`, `skin`), so it can bring a variant of
  what it hides (§4.1).
- **`items`**: things held in hand: `{ label, on (a socket), light?, parts }`. `block` (a 0.2 m cube of
  `$block`), `brush` (a wooden handle, a brass ferrule, a tuft in the selected block's colour) and
  `torch` (a stick, a wrap and a glowing flame; the hand shows it for a block whose registry entry says
  `"held": "torch"`, [`LIGHTS.md`](./LIGHTS.md)). `light` is the point on the socket where the
  light a held block gives off sits (the flame), resolved by the generator to a bone and an offset
  (`Item::light`); a material's `emissive` (shared/textures) makes it self-lit, its colour whatever the light (`Material::emissive`; the torch's flame, a yellow bulb under an orange cone).
- **`clips`**: `{ rig, space?, layer, duration, loop, ease, cycle?, grounded?, blend?, keys }`. A key is `{ t, bones:
  { bone: [x, y, z] degrees }, root?: [x, y, z] metres }`; each bone interpolates between the keys
  that name it, so a key lists only what moves at that moment. `cycle` is the distance travelled per
  loop: a gait plays at `speed / cycle` loops a second. A body gait's `cycle` is two footsteps of the
  sound data's stride for that gait (`shared/sounds` `gaits`; a test pins it), so the feet land with
  the footsteps at a natural cadence (~2 steps a second walking) rather than matching the
  controller's fast 5 m/s walk foot-for-foot (BUGS.md #103: 1.6 m a loop stepped 6.25 a second); the
  feet slide a little at the walk. The arms' gaits have no feet, so their `cycle` sets the hand bob's
  rate (§5).

A part, from the file:

```json
{ "id": "boot_l", "on": "shin_l", "kind": "round_box", "size": [0.17, 0.22, 0.19],
  "at": [0, -0.3, 0], "round": 0.3, "material": "boots", "mirror": true }
```

**Validation** (`rig.mjs` `validate`, run by `gen.mjs` and the tests). A bad entry fails with its
path, e.g. `characters.player.parts[0] (head).kind: "torus" is not one of box, round_box, …`.
Checked: unknown keys, names, shapes and their parameters, bones and sockets that exist (mirrors
included), materials that resolve, repeated ids, every rig bone given a rest offset, accessories
that fit the rig and don't share a place, slots that exist, hidden parts that exist, clips on the
right rig and space, keys in time order, hinges turned about their axis only, joint limits, the
first-person chain connected and its clips keying only it, a `with` naming an earlier part of the
character (not an accessory's), chains naming parts, `grounded` only on a base clip, `blend` 0–2 s —
and **the rest pose**: feet on the ground, the body (without accessories) as tall as `height` within
3 cm, and every chain joined and smooth.

### 4.1 Hair under hats

The hair is three parts: `hair_top`, `hair_back` and `hair_fringe`, the fringe hanging from the top
(`"with": "hair_top"`). A hat says what it covers (`"hides": ["hair_top"]`), and anything hanging
from a hidden part is hidden with it, so the fringe never floats on the forehead without the hair it
grows from (the owner's review: *"a lone brown bar floats across the forehead under the brim"*). A
hat that wants hair showing brings its own: the wide-brimmed hat adds `hat_fringe` and two
`hat_tuft` side locks tucked under the brim, painted with the wearer's `hair` slot so they take any
look's hair colour; the hood hides the fringe and shows none. A new hat chooses by data: hide the top
(the fringe goes too), bring a tucked variant, or both. Tests: in every look of every character no
drawn part hangs from a hidden one, every hat that hides the top hair hides the fringe, and the wide
hat's own hair sits under its brim.

### 4.2 Chains: tails

A chain is a list of parts joined end to end, each on its own bone or riding the last one's. A part's
segment runs along its longest side between the centres of its end caps (half its length less its
radius from the middle), so neighbouring segments overlap into a smooth tube. The chain is joined
when each segment starts within 3 cm of where the last ends, the first starts at its bone's pivot
and on the part it grows from, and no segment turns more than 60° from the last. The validator
checks the rest pose; a test samples every clip of the character (25 times each, every look) and
checks the same, so a clip that kinks or tears a tail fails.

The rule that keeps it joined in motion: **each tail bone's pivot is the end of the segment before**,
so turning a bone swings the rest of the tail about the joint instead of opening a gap. The wolf's
tail grows from the top of the haunch, 40° below the horizontal, then 60° and 70° for the brush and
its dark tip (each part's `rot` lays its long side along the chain); the deer's short tail hangs from
the rump with its white flash continuing it, and its flicks lift it back (+x), not forward into the
rump. Before the fix the wolf's base segment ran across the chain (0.16 m from its pivot) and the
deer's tail hung 7 cm behind the rump.

## 5. The first-person arms

The arms are a **separate view** of the same character, as first-person games do it. Since 0.54 the
arm drawn is the **Peasant's** (the player model others see, §11.10), posed from this view's clips
and chain; the rigid parts below are drawn only with the dev switch `?fparms=rigid`.

- **The same parts** (the rigid arms). The arms view draws the parts on the `firstPerson.bones` chain (and the
  accessories and held item on them) from the same composed model as the full body, with the same
  materials and shading. Nothing is duplicated, so the arms match the body exactly; parts marked
  `"view": "arms"` add close-up detail (knuckles) the body doesn't need, and `"view": "body"` parts
  are left out. A test pins that every body part on the chain is in the arms view. The upper arm's
  sleeve (`upper_arm`, `sleeve_hem`) is `"view": "body"`: the level chop lifts the shoulder in front
  of the eye, where the sleeve showed as a blob at the bottom of the screen, so the arms view draws the
  chain from the elbow down (a `clip_probe` test pins that no upper-arm part is on screen and the
  elbow's end stays off it through the swings).
- **Its own camera and pass.** The chain's first bone is placed at `anchor` in view space, not on
  the chest; there is no head or torso in the view at all, so nothing clips the camera. The arms are
  drawn after the world over a cleared depth buffer, with their own FOV (`fov`, 62°) and near plane
  (2 cm), so they never clip into walls and keep their size when the world's FOV changes (the speed
  FOV, the spyglass). The sun is the world's, turned into view space, so the arms are lit like the
  body would be. The hand and its held block sit in the lower right: at 16:9 and rest, their box
  is ~0.55 of the screen's height, its centre at (0.52, −0.90) in NDC, its top below the crosshair
  (owner's playtest, 2026-10-20: was 0.65 high and up to the crosshair, then 0.43 read too small; set by moving the anchor
  out and ahead, the FOV unchanged; `crates/dwell-characters/tests/first_person.rs` pins it).
- **Its own clips.** `fp_idle` (the arm held into view, breathing), `fp_walk` (a bob on the anchor,
  two dips a loop at 4 m a loop, not the legs' 5 m (1.6 m before BUGS.md #103): ~2.5 Hz at the 5 m/s walk; `fp_sprint` shares
  the 4 m, so its bob is faster in proportion to the speed, ~4 Hz at the 8 m/s run), `fp_break` (a wind-up and a chop down-forward, 0.5 s), `fp_place` (a push
  forward, 0.36 s). They key the same bones as the body's `hold`, `break` and `place`, so a swing
  seen by others is the same gesture.
- **Held items.** The hotbar's block (its own painted tile on every face) or the brush tool, on the
  `grip_r` socket. Tools come later with an item system: an item is data (`items`), so a pickaxe is
  an entry, and its swing a clip.

- **The axe's swings** (ADR 0067, 0.50.36): `fp_chop_level` and `fp_chop_vertical`, the arms'
  `chop_level` and `chop_vertical` roles, played on each axe swing by its direction, and the body's
  `biped_chop_level` and `biped_chop_vertical` (third person, 2026-11-11; before, others saw a
  `break`); a character without them plays its `break`. Their direction is measured on the drawn
  axe's head with the clip probe (DEV_TOOLS.md "Clip probe and clip strip"): the level swing winds
  out to the right and strikes right to left across the screen, the vertical one is raised and
  strikes top to bottom, both through the crosshair at the arc's middle (0.355 s), on the body across
  its front from its right to its left, or down (owner, 2026-11-11: "They don't swing in the right
  direction at all"; the clips' ease is `spline`, so the head doesn't stop at the contact key). The
  arms drive them, not the wrist (owner's review, 2026-11-11: the hands barely travelled): a 0.3 s
  wind-up (the tool's `windupS`) draws the hands back to the right shoulder at eye height (level) or
  up over the head (vertical), then a fast 0.12 s strike (`activeS`) carries the hands across in front
  to the left, or down to the waist, with the head; the keys, first person and body alike, are fitted
  with `clip_probe --fit` to grip, head and blade-facing targets (DEV_TOOLS.md), so the edge leads. Remote players
  play the chop too (WORK_QUEUE item 17): the server steps the swinger's swing count on each chop as
  a break and sends its kind (`SwingKind`: `chop_level`, `chop_vertical`) to clients that said
  `SwingHello` (ARCHITECTURE.md §8.3), whose remote body starts `biped_chop_level` or
  `biped_chop_vertical` as the count steps (`bodies.rs` `swing_of`); an older client, or any
  client of an older server, plays the body's `break`. The held axe is the `stone_axe` item (a stick handle, a knapped
  flint head across its tip, its edge `axe_blade`, a leather lashing), named by the tool's `held` in
  `shared/tools/tools.json`; the vertical swing's hold was `stone_axe_vertical` (`heldVertical`: the
  same parts, another `pose`; 0.50.39). **One mode since 2026-11-14** (owner: "Let's simplify the axe to
  be like the shovel and pick, without the multiple modes"): the axe names no `heldVertical`, so it has
  only its level swing (`ToolDef::stance`), Use does nothing with it, and an older peer's vertical chop
  plays and sweeps level; `fp_chop_vertical`, `biped_chop_vertical` and the `stone_axe_vertical` item
  stay as the default vertical role and hold a two-stance tool's data could name. The blade faces away
  from the eye in both holds and leads the head through each swing (`tests/axe.rs`; it was held
  backwards before). The clips are timed to a miss (0.62 s: wind-up, arc, follow-through,
  recovery); a hit drives them (`Animator::drive_action_weighted`): held at contact through the
  hit-stop, then the held pose faded straight back to the arms' rest over `recoverHitS`, and the clip
  stopped at the swing's end (`Animator::stop_action`). Before 0.54.x a hit played the clip backwards
  to its start (a vertical swing's head back up over the shoulder and down again) and let it run on
  from there, a second swing (BUGS.md #93; `clip_probe` `one_swing_draws_one_stroke_hit_or_miss`).

- **Each tool's swing onto the crosshair** (owner, 2026-11-14: "each tool should be rotated slightly
  around the Y(?) in your hand so you can see the head of it. Also, when it swings it should swing
  toward your crosshair, so kind of to the left and forward, so the head of it hits your cross hair.
  Ensure the hit happens when it 'hits' your crosshair."). Each held tool is turned about its handle
  by its prop's `hold.yaw` (props.json; ITEMS.md §1a) so its head's flank shows at rest, first and
  third person alike. Each break tool names its own arms clip (`breaking.tools[].clip`:
  `fp_break_stone_pickaxe`, `fp_break_metal_pickaxe`, `fp_break_wooden_shovel`,
  `fp_break_metal_shovel`; their heads sit at different lengths, so one shared `fp_break` could not
  put them all on the crosshair): drawn back out to the screen's right by 0.14 s, swung in to the left
  and forward, the head on the crosshair's ray at the tool's `contactS` (0.26 s), when the hit lands
  on what the crosshair holds then (`hits.at_contact`, BLOCK_DAMAGE.md §11), then back to rest; keys
  fitted with `clip_probe break_<item> --item dwell:<item> --fit`. Others see the body's `break`
  (`swing_as` falls back to it). The axe's level chop already crosses the crosshair at its contact
  (0.355 s). `clip_probe` `tool_swing_tests` pins, for every tool: the head within 0.12 of the
  crosshair on screen and 8 cm of its ray in the world at contact (both faces), nearest the crosshair
  then, a clip key at a break tool's contact, the swing coming in from the right, and the head on
  screen and clear of the hand at rest, turned to show more of it (`clip_probe::head_view`). Probe
  sheets: `docs/clip_probe/tool-swings/`.

**The sword (WORK_QUEUE item 35).** A `weapon` tool swings through the same arms clips as the axe
(`chop_level` right to left, `chop_vertical` top to bottom, fitted with `clip_probe --fit`), so its
`swing` keeps the axe's timings (0.3 s wind-up, 0.12 s arc, 0.36 s recovery after a miss), the contact
at the clips' strike. Its holds are `sword` and `sword_vertical` (shared/characters `items`: no parts,
the prop drawn as its model; the poses lean it as the axe's). **Outstanding (local):** slash clips of
its own (`fp_slash_level`, `fp_slash_vertical` and the bodies', the blade's edge leading, fitted with
`clip_probe --fit` and pinned by the probe's direction and edge tests, the clip named per tool), once the
single sword's grip is measured from the FBX (ITEMS.md §1a′); and the block's raised pose (§ ARCHITECTURE.md
"Weapons": a player's raised block turns an NPC's strike across its blade; one past it hurts).

### 5.1 Your own body in first person **[built, C1b; drawn from the Peasant since 0.54, §11.12]**

The owner (2026-10-21): "I want to see legs in first person, particularly when sliding." The
answers (question tool):

- **Full body, no head.** In first person you see your own body from the neck down, playing the
  same clips other players see. The first-person arms view stays as it is, drawn on top; the full
  body's arms are hidden in first person so there are never two pairs.
- **Always, when in view.** Look down while walking and you see your feet; slide and the legs come
  into view at the bottom of the screen.
- **The constraint** (verbatim): "The main thing to watch out for with full body draw is not
  clipping the camera into the player model." No body geometry may come inside the camera's near
  plane or fill the view, in any clip or pose, looking fully down or up, on both faces.

Since 0.54 the body drawn is the **Peasant's** skinned mesh (§11.12): what it leaves out is cut by
skin weight (`models.json` `firstPerson.body`), and where it stands is this section's placement, the
same data (`back`, `lookDown`, `clear`, `near`) over its skinned vertices. The rigid body described
here is drawn only with `?fparms=rigid` (with the rigid arms, for comparison).

**The design** (data: `firstPerson.body` in `characters.json`; code: `dwell-characters` `own.rs`,
`render/characters.rs` `own_frame`):

- **What it hides.** `hideBones` (the head, so its hair, face and hat; both arm chains, with gloves
  and cuffs, since the arms view draws your arms) and `hideParts` (the neck, and what is worn round
  it: the hood's mantle, the scarf's wrap, whose broad faces came within 13 cm of the eye in the
  sweep). `"view": "arms"` parts are never in it. A part added on a hidden bone is hidden by data
  alone. The arms view stays on top as it was, holding the item; the body holds nothing.
- **Where it stands.** On your feet, turned to your look's yaw, and **leaned back from its soles**
  (`own::lean`, a shear: each point moved along the body's −z by the offset × its height over the
  soles ÷ the eye's): `back` (0.1 m at the eye) always, `lookDown` (0.3 m) more looking straight down
  (by the sine of the downward pitch). The soles stay where you stand, on the ground and on their
  shadow, on flat ground, ramps and slopes alike (BUGS.md #142: moved back whole, they stood 0.1–0.4 m
  behind you, off their shadow and over or under a slope, and "seemed to be floating"). A pose that
  still brings a vertex within `clear` (0.22 m) of the eye (the crouch, whose clip leans the chest
  forward to the 0.8 m crouched eye, under an eye easing out of it or lagging a step low) is then
  moved back whole as much more as clears it; a body off its feet (its lowest point 12 cm up, eased
  from 4 cm) or in a role that stands on nothing (`own::stands`: swim, climb, fly) moves back whole
  instead of leaning (`own::keep_clear`, per frame from the posed vertices). It is computed in the
  body's own frame (+y up, the feet at the origin), so face B is the same.
- **Safety net.** Fragments within the camera's near plane (5 cm) plus `near` (0.08 m) of the eye
  are discarded in the shader (`Instance::cfg.x`), for any pose the sweep has not seen.
- **Shadow.** The whole body, head and all, is still cast into the shadow maps as before
  (`cast_only`); the drawn one casts nothing.
- **The test** (`render::characters`'s `your_body_never_comes_near_the_camera_or_fills_the_view`,
  `both_faces!`): every body clip at six phases, the swings (hold, break, place) on the idle and the
  walk, every look, the pitch from −90° to 90° in 15° steps, the eye at its height, a step low
  (`max_step_lift`) on the ground and, crouched, still at the standing eye: no triangle (not just
  vertex) within 0.13 m of the eye (the nearest 0.146 m), the body over at most `fill` (0.5) of a
  16:9 screen at the base FOV and 1.25× it (the most 48.5%, swimming looking straight down;
  standing straight down 24%), the feet in view looking down (−75° and below) and the legs while
  sliding (−15° and below). With the offsets at 0 it fails: a triangle 4.3 cm from the eye, inside
  the near plane.
- **What it does not do.** At a level look while sliding the legs are just below the frame: the
  crouched eye is 0.8 m up and the feet on the ground ahead, 60° below the horizon, past the 37.5°
  half FOV; they come in from about 15° down. Showing them level would need a slide camera (lower,
  or pitched) or a slide clip with the lead leg raised, a question for the owner (§10).

### 5.2 The camera's sway with the swing **[built]**

The owner (2026-11-12): "The camera could have some sway with the chop." The view leans and kicks a
little with each swing of the axe; the aim never does.

- **Data.** Each tool's `swing.camera` in `shared/tools/tools.json`, per swing kind (`level`,
  `vertical`): `keys` over the swing's **phase time** `t` (0 its start, 1 the wind-up's end, 2 the
  arc's end, 3 a miss's recovery's end, so the keys follow the timings when `windupS`/`activeS`/
  `recoverMissS` change), each `yaw` (degrees toward the screen's right), `pitch` (up), `roll` (the
  view leaning right) and `bob` ([right, up, back] metres along the view's own axes), eased between
  keys; and a `kick` at contact (the same offsets, dying away over `decayS`). The generator checks
  the keys start and end at rest (t 0 and 3, every offset 0), run in order, and stay within ±10° and
  ±0.1 m; a tool with no `camera` has no sway (`shared/tools/gen.test.mjs` adds one by data alone).
  It replaces the swing's old `kickDeg` and its hardcoded wind-up/jolt curve.
- **The stone and metal axes.** Level: a lean back and right into the wind-up (yaw +1.8°, roll
  +1.4°, the eye 1.5 cm back and 1.2 cm right), a turn left through the strike (to −2° at the arc's
  end, the way the head goes on screen), settling over the recovery; the kick a small dip and recoil.
  Vertical: a pitch up of 2.2° on the wind-up, down through the strike, and a 1.4° dip at contact.
- **Hit and miss** (`chop::swing_camera`). Up to the contact the sway follows the keys on a miss's
  timeline. A miss runs on through them, kicking at `kick.miss` (0.35) as the head passes the arc's
  middle. A hit holds the contact's offset through the hit-stop, eases it home over the pull-out,
  and kicks at full size into a wood, at `kick.bounce` (1.6×) off anything else. Zero before the
  swing, at its end and after it.
- **The view only** (`chop::swayed_view`). The game passes the unswayed eye, yaw and pitch to the
  targeting, the outline, the listener, the swing sent to the server and the facing; the swayed pose
  goes only to the renderer's `set_camera`, with a blast's shake. Face-local: the yaw toward the
  screen's right goes through `FaceFrame::handed`, the roll and bob along the view's own axes.
- **Setting.** Settings → Motion → **Camera sway** (`motion.cameraSway` in the append-only
  `dwell.motion` record; on, off when the browser asks for reduced motion), `Client.setCameraSway`.
- **Tests.** `chop::sway_tests`: zero at rest and back to zero after every kind of swing, the level
  strike's yaw turning left after a lean right, the vertical chop's pitch up and dip, a hit kicking
  harder than a miss and a bounce harder than wood, the setting off leaving the view the aim, the
  same way on screen on both faces, and the block the aim picks unchanged through every swing with
  the sway on or off (`both_faces!`) while the swayed view would have picked another. The clip
  probe prints the offset per sample (DEV_TOOLS.md "Clip probe").


## 6. Poses and animation

Clips are keyed rotations on the rig (and a root offset for bob), sampled and layered:

| Character | Base | Hold | Action |
| --- | --- | --- | --- |
| Player (body), defeat (§11.13) | `biped_kneel` (1.3 s, one-shot, held: onto the left knee, the right raised, head bowed, the right hand on the raised knee), `biped_kneel_sword` (the same, the fist on the hilt of the sword planted before the knee), `biped_stand` and `biped_stand_sword` (1.4 s: rising to idle, the sword drawn up out of the ground back into the hold) | | |
| Player (body) | `biped_idle` (breathing, 3 s), `biped_walk` (1 s, 5 m a loop, two footsteps of the sound data's 2.5 m walk stride: ~2 steps a second at the 5 m/s walk; legs, counter-swinging arms, hips and chest twist, bob), `biped_sprint` (0.66 s, 5.6 m, two 2.8 m run strides, ~2.9 steps a second at 8 m/s: chest forward, arms pumping, high knees), `biped_crouch` (a deep squat, chest forward), `biped_crouch_walk` (1 s, 2.2 m, two 1.1 m crouch strides), `biped_slide` (low and leaning back, the lead leg out, the other folded under, the left arm out for balance), `biped_jump` (0.42 s, one-shot: a dip, the push onto the toes with the arms swinging up, then knees tucked), `biped_fall` (legs loose, arms up and out), `biped_land` (0.4 s, one-shot: the squash on touching down, to standing), `biped_climb` (hand over hand, 1.2 m a loop), `biped_swim` (a breaststroke and a frog kick, leaning into it), `biped_fly` (a hover, legs trailing) | `biped_hold` (the right forearm forward) | `biped_break`, `biped_place` |
| Player (arms) | `fp_idle`, `fp_walk`, `fp_sprint` (a bigger, faster bob and the arm pumping), `fp_slide` (the arm out to the right and lowered), `fp_jump` (a dip on the take-off, the arm lifting with the push), `fp_fall` (raised a little, fluttering), `fp_land` (a dip, back to the hold) | (in the base) | `fp_break`, `fp_place` |
| Wolf | `wolf_idle` (tail sway, head turns, an ear flick), `wolf_trot` (0.56 s, 1.4 m: diagonal pairs, a suspended bob, the tail up and swaying) | | |
| Deer | `deer_idle` (head turns, ear and tail flicks), `deer_walk` (1.2 s, 1.1 m: four beats, left hind, left fore, right hind, right fore), `deer_graze` (6 s: head down to the grass, nibbling, a look up with ears forward, down again) | | |

Layering is `base`, then `hold` (when an item is held), then `action` (a swing), each replacing the
bones it keys: the player walks with the block held in front and swings without stopping. A test
samples every grounded base clip and checks the lowest point stays within 6 cm of the ground (no foot
through the floor, no floating); the crouch, crouch-walk and slide stay low (under 1.3 m, the slide
1.4 m) and the slide's hand reaches out past 0.45 m. The new clips' legs were solved with two-bone
IK onto planted feet, then rounded to whole degrees in the data.

**The controller's states → roles** (`PLAYER_CONTROLLER.md` §3; the state comes from what snapshots
already carry, §9.3):

| Controller | Body role | Arms role |
| --- | --- | --- |
| `Idle` | `idle` | `idle` |
| `Walking` (plays at `speed / cycle`) | `walk` | `walk` |
| `Running` | `sprint` | `sprint` |
| `Crouching`, still / moving | `crouch` / `crouch_walk` | `idle` / `walk` |
| `Sliding` (the steep slide and the sprint slide) | `slide` | `slide` |
| `JUMPED` event, then `Jumping` | `jump` (one-shot) | `jump` |
| `Falling` (and `Jumping` after the jump clip ends) | `fall` | `fall` |
| `LANDED` event | `land` (one-shot, then the ground state) | `land` |
| `Climbing` | `climb` (at `climb speed / cycle`) | `idle` |
| `Swimming` | `swim` | `idle` |
| `Flying` | `fly` | `idle` |
| hotbar item / an edit | `hold` / `break`, `place` | `break`, `place` |

**Transitions.** Switching base clips cross-fades from the old pose to the new over the new clip's
`blend` (0.25 s into the sprint, 0.12 s into the slide, 0.06 s into the jump, 0.05 s into the land;
0.2 s when it doesn't say), every bone either clip keys taking part (a bone one clip doesn't key is at
rest in it). The Lab's **Transitions** player previews it: presets (walk → sprint → slide → walk;
idle → jump → fall → land → idle; walk → crouch; climb, swim, fly; the wolf's trot, the deer's graze) or a sequence built clip by
clip, the jump's rise drawn as the controller's 1.25 m arc. The death pose is still to come.

## 7. Tools: generator, tests, the Character Lab

- **`shared/characters/gen.mjs`** validates the data against the shared style and writes the data,
  the style and the two modules (`rig.mjs`, and `shared/textures/paint.mjs`, the painter) into the
  Lab page between its generated markers. CI regenerates the page and fails on any diff, so editing
  `characters.json`, the palette or the materials means running `node shared/characters/gen.mjs`.
  It also writes the game's Rust tables (§9.1): `crates/dwell-characters/src/characters.gen.rs` and
  `characters.tiles`, and the test fixture's (`fixture.gen.rs`, from the data plus
  `shared/characters/fixtures/*.json`); CI fails on stale output.
- **`shared/characters/gen.test.mjs`** (`node --test`): the data valid and the page fresh; 36 bad
  entries each failing with its message; a part, an accessory and a variant **added by data alone**
  composed and worn (a mirrored pauldron reaches past the shoulder; a top hat hides the hair and
  stands on the head); the held item on its socket and the arms view sharing the body's parts;
  sampling, looping and layering; feet on the ground in every grounded clip; hair never left floating
  under a hat (§4.1); every quadruped's tail a chain, joined and smooth at rest and through every clip
  in every look, and a turned or detached segment caught (§4.2); a body clip for every controller
  state and arms clips for the ones that show (§6); cross-fades over every keyed bone.
- **The [Character Lab](./prototypes/character-lab.html)** (three.js, standalone, publishable):
  the player full body, the first-person view (a little world, the hotbar, the arms in their own
  pass), the wolf, the deer and a group to scale with 1 m blocks; orbit, front/back/side/¾ views and
  a turntable; clip playback with a scrubber and speed, break and place swings, and the transitions
  player (§6); looks (variants),
  accessories by place, colour slots, the held item and block; a parts list (click a part in the view
  to select it) with live editing of every field, duplicate, delete and add; the silhouette check,
  brush strokes, outline, bones and sockets, and the game's tone mapping; validation by the same
  `rig.mjs`; copy the whole file or one character back as JSON.

To add, by data: a **part** (an entry in a character's `parts`), an **accessory** (an entry in
`accessories` with its place and sockets; add it to a variant), an **outfit** (a variant: accessories
and slot colours), an **item** (an entry in `items` on a socket), a **clip** (an entry in `clips`,
named by a role), a **creature** (a character on an existing rig with its own proportions and
parts; or a new rig first).

## 8. Data flow

```
shared/textures/palette.json, materials.json ─┐                               ┌► docs/prototypes/character-lab.html
shared/characters/characters.json ────────────┼─ gen.mjs (rig.mjs validate, ─┼► crates/dwell-characters/src/characters.gen.rs, .tiles
shared/characters/rig.mjs, textures/paint.mjs ┘   compose every look)        └► fixture.gen.rs, .tiles (+ fixtures/*.json; tests)
dwell-characters (meshes, clips, animator) ─► dwell-client bodies.rs (animators) ─► render/characters.rs (bodies, arms pass)
```

## 9. In the game

**[built, C1]** unless marked otherwise. ARCHITECTURE.md §5.3 has the architecture; this section the
choices.

### 9.1 Meshes and rendering

- **Built as designed below**, with these specifics: the Rust module is a new crate,
  `dwell-characters`; `gen.mjs` composes every look in JS (rig.mjs `compose`, the one composer), so
  the Rust side reads looks as flat parts on bones and only meshes, samples and selects; the brush
  tiles are baked as luminance over the tile's mean (the Lab's `lum(tile) / uTileLum`); the shader
  scales the ramp by the frame's light on the fragment's face (`CHARACTER_EXPOSURE` 0.5, tuned by eye)
  so night and face B's lights reach characters; the outline (~6 mm, dropped with the small parts past
  64 m) is **off for now** (owner, 2026-10-21: the hull showed through cutout held items such as grass
  as dark faces; `render/characters.rs` `OUTLINES`); the shader always draws the brush tiles;
  the held block uses its atlas tiles.
- **Rigid parts, not skinning.** Each part is a rigid mesh on its bone: no weights, no vertex
  skinning, no bind pose. Chunky parts read better rigid (the storybook look has visible joints),
  the data stays a list of primitives a tool can edit, and a character draws as one instanced batch
  (one instance per part: a bone matrix times the part's matrix). Skinning would need weights a tool
  can't reasonably author, against the extendable-system rule.
- **Generated meshes.** A Rust module (`dwell-look` or a new `dwell-characters`) builds each kind's
  unit mesh once (rounded boxes per `round` bucket), and `gen.mjs` writes `characters.gen.rs` (rigs,
  characters, accessories, items, clips) the way `shared/look/gen.mjs` writes its tables; the game
  resolves material names against the painterly set (ADR 0040).
- **Shading.** A character shader in the raster renderer: the ramp shading of §2 with the material's
  tile at its overlay, then the frame's tone mapping and fog like terrain; the outline as a second,
  back-facing draw.
- **The arms pass.** After the world and the water, before the HUD: clear depth, draw the arm chain
  with its own projection (`fov`, a 2 cm near plane), the sun turned into view space. Not drawn while
  dead (the body is drawn instead, as today).
- **Distance.** Past ~64 m a character drops its outline and small parts (eyes, buckles: a size
  threshold, data-free); past the far view it isn't drawn.

### 9.2 Remote players

**Since Phase 54 S1 (§11) another player's body is drawn as the skinned Peasant** from its role;
the pose below still drives its held light, your arms and your own body.

The capsule is gone: `PlayerView` carries the feet, face, yaw, death, the look's name, the pose the
game animated (`bodies.rs`, one `Animator` per remote player from its interpolated snapshot) and
what the hand holds. A frame samples one moment of the snapshots, so a jump also starts when its
first Jumping snapshot arrived since the last frame (`RemoteView::jumped`, `MoveInput::jumped`): at a
few frames a second the frame can fall past the 0.33 s rise, or past the whole jump, and the body
would otherwise go straight to the fall or the landing, or miss the jump. The jump is noted when its
snapshot arrives, not by its time: a slow page reads its snapshots late, in bursts, often after the
interpolation time has passed the time they were sent, and a long frame reads more of them than the
buffer keeps (`remotes.rs` `a_jump_is_reported_however_late_its_snapshots_are_read`). The local player is drawn as the full body only when dead (lying on its back,
seen from the death camera) or in a future third-person camera. **Face B**: a body there is turned a
half turn about its forward axis (a proper rotation: the winding and its handedness hold).
**Steps** **[built, except the step pose]**: a remote body's root is drawn at its feet plus the
step view's offset (`StepSmoother::follow`: its interpolated step-up followed at no more than a
45° ramp at its speed, PLAYER_CONTROLLER.md §9), and `MoveInput::foot_ground` (the render-side
ground under each foot from the last pose's foot positions, within `max_step_lift()`, face-local)
feeds the animator's `plant_feet`: the body drops by the lower foot's ground when it is below
the feet, and each leg bends by two-bone IK (thigh forward, shin back, foot level) to lift its
foot by the rest. `Bodies::step_started` reports a step's start, the hook for a step pose
[planned].

### 9.3 Netcode: what poses need

Poses are **not sent** **[built]**. Each client animates others from what snapshots already carry
(§8.3): position (velocity for the gait rate), `yaw` and `pitch` (the body turns with yaw; the head
60 %, the chest 15 % and the held arm 50 % follow pitch, added on the clips), `state` and `flags`
(grounded, crouched, climbing, swimming, flying, face B, dead). The clip for a state is §6's table
(`dwell-characters` `animator::body_role`): fly, swim and climb from their flags, jump while
airborne and rising faster than 0.5 m/s along the face's up, else fall; the landing one-shot when
touching down slower than 1.5 m/s (faster goes straight into the gait, so the feet don't slide);
slide (the steep slide and the sprint slide are both `Sliding`), sprint, walk, crouch and
crouch-walk by speed (0.4 m/s). **The speed is over the ground carrying the player** (0.50.65; owner,
2026-11-09: walking played while standing still on moving bodies): the controller's state is its motion
less the carry (`PLAYER_CONTROLLER.md` §3, `step_state`), and the animator's velocity, the gait's clip
rate and the footsteps' strides are the velocity less the moving ground's. Your own take off the
controller's `base_velocity` (`ClientState::carry`); a remote's is the drawn body under its feet, found
by the client from the pieces' snapshots (`Pieces::ground_velocity`: a ray ¼ m either side of the feet,
the body's velocity and spin at that point; `bodies::over_its_ground`), so nothing new is sent. A
remote over a body the client no longer draws reads as on the world's ground. The rest, as built:

- **The look** **[planned, C2]**: which character, variant, accessories and slot overrides a player
  wears, by name. Everyone wears the default look (`wanderer`) for now: sending it is a message, a
  settings record, a picker and server validation, more than C1 needed. To come: sent once on join and
  on change, reliably, validated by the server against its character data (unknown names fall back to
  the default look, as unknown blocks do in registry sync, ADR 0038). The renderer already draws any
  look by name (`PlayerView::look`).
- **What the hand shows** **[built, 0.39.3]**: a block's registry `held` names its item (`torch`;
  `card`, a flat card of its tile, for the ladder and tall grass); any other block is the `block`
  item, a ½ m piece whose sides show the tile's top half (part `sideV`, for a `$block` box),
  **carried on the upturned palm** (0.39.4): an item's `pose` adds turns to bones while it is held,
  on top of the clips (`anim::with_item`; the block's turns the right hand palm up and lifts the
  forearm a little), so the torch keeps its forward grip. Owner, 2026-10-28: the held blocks didn't
  look like the hotbar's ½ m pieces, a ladder or grass held as a textured block looked bad, and a
  piece held on its edge made no sense for a hand ("hand facing forward would make sense for
  torch").
- **The held item** **[built, protocol v17]**: a `u16` per remote player in every snapshot (a block
  state, the server's id, in the low 15 bits; `0x8000` the brush tool painting with it; 0 an empty
  hand), from a reliable `HeldItem` the client sends when its hand changes (the hotbar's block, the
  brush tool on or off), mapped between the client's and the server's ids (registry sync). **Chosen
  over an event on change** (§10 Q9): snapshots are the one per-player stream, so a late joiner sees
  it at once and a lost datagram costs nothing, for 2 bytes a remote player (32 players × 20 Hz:
  1.3 KB/s); an event would need its own state sync for joiners.
- **Swings** **[built, v17]**: `VoxelModification` doesn't name its editor, so a swing rides in the
  snapshot too: a `u8` per remote player, a count (6 bits) the server steps on every
  `BlockEditRequest` and `RegionEdit` it receives from that player, refused or not, and whether it
  broke or placed (`swing_flags`); a client starts the swing when it sees the count change (not on
  the first value it sees). Brush strokes and region tools swing as a place.

The held item and swings changed the protocol (v17), so they ship on **a new compatibility line**:
the owner raises `package.json` to the next minor.

### 9.4 Choosing a look: the Character pane **[built]**

The owner's decisions (2026-11-26, WORK_QUEUE "Cherry-picked next" 2): paint "face by face, own map", "full face
painting freedom … no per section", 7 colours ("7 editable slots"), starting from "the model's current colours";
"Brush, Fill connected"; hat off dropped for now; the 60 % mesh (what every view draws, the helm's third person
included); the rest pose; undo, redo and reset; mouse and controller (touch later). The first painter (0.76: the model
a 30 m giant on an empty stage, flown round with theater's free camera) was replaced (owner, 2026-12-13: "a much less
integrated version of it with a simple pane that allows basic camera adjustments instead of free flying. Shouldn't be a
real player driving it. And it should be useable from within the settings menu"; WORK_QUEUE, the Character painter
rebuilt): it ran in the world with its own pointer lock, turned the wrong way and could stay open (BUGS.md #261).

- **Paint** (`dwell-models` `paint.rs`): 7 slots, each a ramp of `PAINT_RAMPS` (the palette minus models.json
  `palette.exclude`, generated by `shared/models/gen.mjs`), and a slot per face of the 60 % mesh (`PAINT_LEVEL`).
  `default_paint` starts from the model: skin, hair, hat, shirt and trousers take slots 1–5, the other faces' two
  commonest colours slots 6–7 (the bands' four colours snap to the nearest slot). Other levels take each face's slot
  from the painted level's nearest face. `Editor` paints it in the model's own space (life size, the soles at y 0,
  facing +z, at rest): `hit` along a ray, `brush` (faces whose centres are within the radius of the hit), `fill`
  (faces joined by an edge in the hit face's slot, one undo step), `set_slot`, `undo`, `redo`, `reset`.
- **The pane** (`client/src/ui/characterPane.ts`, data `shared/characters/pane.json`): Settings → Character, the
  same page from the title screen and in a world; no player, world or game camera behind it. A preview canvas drawn
  with WebGL2 (flat-shaded triangles coloured by face), the engine the WASM `PaintPane` (`dwell-client`
  `web/paint_pane.rs`, over `Editor`), loaded the first time the page shows: this build's WASM in a world or on its
  own menu, the latest build's `tools.js` (`paneDeps`) on the launcher's menu. Camera: drag turns the model as if
  grabbed (right: its front moves right; down: its top tips toward you), the wheel or the Zoom slider zooms, the
  Height slider or a middle drag moves the focus up and down the body, and the view buttons (pane.json `views`: front,
  back, left side, right side, top, below) jump there. Painting: left drag paints with the brush (its ring drawn at
  the cursor), right click fills (or left click with the Fill tool), 1–7 or a slot picks a colour, the chosen slot
  again opens the palette, [ ] or − + size the brush, Undo / Redo / Reset buttons and Ctrl+Z / Ctrl+Shift+Z. The
  pane never takes the pointer: leaving the page or closing Settings ends a stroke, closes the palette and lets go of
  a controller, and the game takes the mouse back as it does after any menu.
- **Controller** (pane.json `pad`): the menu reaches the preview; A on it gives the controller to the pane
  (`GamepadInput.takeover`), B gives it back to the menu (that B is not also Back). The left stick turns and tilts as
  a drag does, the right stick's up and down zooms, the d-pad's up and down moves the focus and its left and right
  size the brush, RT paints at the centre, LT fills there, the bumpers pick a slot, Y steps its colour, X undoes.
- **Kept and seen**: each finished change (a stroke's end, a fill, a colour, undo, redo, reset) is saved on this
  device (`dwell.look`) and, in a world, worn at once (`Client.setOwnLook`) and sent to the server (`players.looks`,
  ARCHITECTURE.md §protocol), which tells every other client; a look painted from the title screen is worn in the
  next world. Each look is drawn from its own copy of the player mesh coloured by face: your shadow, first-person body
  and arms, and your whole body when it is drawn as a player (the helm's third person, defeated: `Looks::player_keys`
  puts your own look under your id, BUGS.md #260).

### 9.5 Creatures **[planned, C3]**

The wolf and the deer are art only here. Spawning, AI (wander, graze, flee, hunt), their physics
bodies and netcode (Tier 1 entities, §7.2) are a later phase; the clips are shaped for it (gaits with
a `cycle` for speed-matched playback, `graze` as a loop an AI can enter and leave at the head-up
key).

### 9.6 Cost **[measured, C1]**

Chrome on an Apple GPU, 1280 × 720, unthrottled, the machine busy with other agents' builds (so read
the differences, not the absolutes), `__dwell.puppets` standing in for remote players in view:

| Bodies | `gpu.frame` p50 | `gpu.near` p50 | Draw calls | Triangles |
| --- | --- | --- | --- | --- |
| 0 (arms only) | 12.98 ms | 6.15 ms | 1,246 | 1.24 M |
| 1 | 13.01 ms | 6.56 ms | 1,250 | 1.26 M |
| 8 | 12.38 ms | 6.03 ms | 1,278 | 1.42 M |
| 32 | 13.11 ms | 6.65 ms | 1,374 | 1.97 M |

A body is 4 draws (body and item, each with its outline) and ~23 k triangles; 32 are within the
noise. The CPU's frame stays ~1.2–1.4 ms (`frame.cpu`). Your arms' pass (`gpu.arms`) overlaps the
others on a tile-based GPU; with it on and off `gpu.frame` moved less than the run-to-run noise.
GPU memory: one mesh per look (wanderer 385 KB, ranger 420 KB, tinker 428 KB), its far version, the
arms 55 KB, the block 1 KB and the brush 21 KB: 0.49 MB with everything the run drew. Uploads: 1,280
bytes of uniforms a body a frame (41 KB at 32 bodies with the arms).

## 10. Open questions for the owner

**Assumed for C1 until answered** (the Lab's defaults): the proportions as they are (Q1); everyone
wears the wanderer (Q2, Q8); dot-eye faces (Q3); the ink outline on, as an inverted hull (Q5); the
arm low on the right with only the right hand (Q6, the data's anchor and its 62° FOV); a held item
in the right hand only; the death pose is the whole rest pose lying on its back (Q4); the crouched
body is the crouch clip as drawn, poking above a 1-block crawlspace (Q4); creature scale untouched
(Q7, no creatures drawn).


1. **Proportions.** The player is chunky with a big head (a fifth of 1.8 m) and big hands and boots.
   Keep, or go less stylised (smaller head, longer limbs) or more (a quarter)?
2. **The three looks.** Wanderer (wide hat, backpack, bedroll, gloves), ranger (hood, cape, bracers,
   satchel), tinker (braids, scarf, bright cuffs, satchel). The right archetypes? How many at
   first, and should players mix accessories freely or pick whole outfits?
3. **Faces.** Dot eyes, brows and a nose, no mouth. Add a mouth line, or faces as decals later?
4. **More clips.** *Answered (2026-10-20):* sprint, slide, jump (take-off, air, landing), crouch and
   crouch-walk, fall, climb, swim and fly, with first-person sprint, slide and jump. Still open: the
   death pose, and whether the crouched body should fit the 0.9 m crouch capsule (with the big head
   its top is ~1.2 m, so it pokes ~0.2 m above a 1-block crawlspace's ceiling when seen from outside).
5. **The outline.** Keep the thin ink outline in the game (one extra draw per part), or rely on the
   rim and the palette?
6. **First-person framing.** The arm sits low on the right with the block at about a third of the
   screen's height. Bigger or smaller, and should the left hand show too (both hands, or only for
   some items)?
7. **Creature scale.** The wolf stands 1.08 m at the ears (a big, storybook wolf); the deer 1.72 m
   (2.1 m with antlers). Right against a 1.8 m player and 1 m blocks?
8. **Character identity.** Player looks per player (browser) and sent at join, as §9.4 proposes? And
   may servers add their own looks?
9. **Netcode cost.** Is a byte or two per remote player in snapshots (held item) acceptable, or send
   it only on change as an event?
10. **Legs in a level slide** (§5.1). Your legs show sliding from about 15° down; looking level they
    are just below the frame. Keep, or add a slide camera (lower or pitched a little down) or raise
    the slide clip's lead leg so they show looking level?

## 11. Skinned models **[in progress, Phase 54: S1 built, S3's wandering animals built]**

[ADR 0070](./adr/0070-skinned-models.md). The owner's decision (2026-11-09): **skinned models from
the Unity Asset Store packs replace the rigid-part characters**, restyled first by **remapping**
their colours to the palette (repainting with the painterly textures is a later consideration);
characters and animals first, the tools pack after.

### 11.1 The pipeline

- **Import** (`shared/models/import.mjs` → `blender_import.py`, Blender headless; run by hand with
  `--from <unpacked packs>`): FBX → GLB in `shared/models/glb/`, the GLBs checked in as the source of
  truth. The meshes are joined into one; every face takes one palette colour (§11.2); texture and UVs
  are dropped; four joints a vertex; clips named by their last word and sampled at 15 keys a second.
- **Data** (`shared/models/models.json`): per model its GLB, `source` (pack and paths, to rerun the
  import), `scale`, `yaw`, `remap`, `fallback`, and `roles` (role → `{clip, speed}`); `player` names the
  model other players are drawn as. Edit it, then `node shared/models/gen.mjs`.
  The Peasant's `scale` (1.09 since BUGS.md #140) puts its eyes at the controller's eye height (1.62 m) with its
  soles on the collider's bottom (`the_peasant_stands_on_its_soles_with_its_eyes_at_the_cameras`).
- **Generator** (`gen.mjs`): validates against the GLBs and the palette and writes
  `crates/dwell-models/src/models.gen.rs` (and `fixture.gen.rs` from `fixtures/`: the two-joint test
  model, made by `fixtures/make_two_bone.mjs`). CI runs it and `gen.test.mjs` and fails on a diff.

### 11.2 The palette remap

A face's colour is the median of five samples of the pack's texture (its centre and halfway to each
corner), snapped to the nearest stop of `shared/textures/palette.json` in Lab, and replaced by that
stop's **ramp's base**: the renderer paints the shadow and light. `palette.exclude` keeps utility and
effect ramps out; a model's `remap` (`"#rrggbb": "ramp.stop"`) overrides a colour within 12 ΔE. The
Peasant's greens land on `wool_green` and `leaf`, its skin on `skin_fair`, its hat on `heartwood`;
small painted detail inside one face (its eyes) is lost.

### 11.3 Clips and roles

`dwell-models`' `Player` plays the clip for the body's role (`body_role`'s names) at its speed, the
`fallback` role's for roles a model has none for; a change of clip cross-fades over 0.2 s
(`anim::BLEND_S`), a change of speed on the same clip keeps its phase. The Peasant has `idle` and
`walk`: `sprint` is the walk at 1.8×, `crouch_walk` 0.6×, `slide` 0.4×; jump, fall, land, crouch,
swim, climb and fly play idle until clips are added. The animals map `idle`, `walk` and `sprint`
(their `run`). Since 0.52.35 the Peasant as a player is posed from the characters rig's clips
(§11.9); its own clips are the fallback for a body given no rig pose.

### 11.4 Drawing

`render/skinned.rs`, inside `CharacterRenderer`: GPU skinning (a 64-joint block per body), the
characters' ramp from the vertex's palette colour, the same lights and shadow maps; both faces through
`place_frame`. ARCHITECTURE.md §5.3 has the details and sizes.

### 11.5 Held items and your shadow (phase 2)

- **Held items on the skinned hand**: a model's `hand` (`models.json`: `joint`, `bone`, `at`, `rot`)
  puts the rigid rig's hand bone (`hand_r`, where the held items of §6 are authored) on the skin
  joint (the Peasant's `hand.R`) this frame: the joint's world matrix with the model's scale taken
  out, then `at` (metres, in the joint's frame) and `rot` (Euler XYZ degrees). The item's own turns
  of the hand (the axe's tilt, its `pose`) are applied on top, so the axe, the torch, blocks and held
  looks are drawn by the rigid renderer, from the same data, swinging with the walk clip; the held
  light rides the same frame. A model with no `hand` (the animals) holds nothing.
- **Your shadow** (the `cast_only` body) is the Peasant, into the nearest cascade only, with your
  held item in its hand: your shadow is what others see.
- **Your own body** seen in first person (§5.1) and your first-person arms are the Peasant's
  since 0.54 (§11.12, §11.10): nothing of the player is drawn rigid except under `?fparms=rigid`.

### 11.6 The animals in the world (phase 3, ADR 0073)

- **Creatures** (`shared/creatures/creatures.json`, ADR 0073): since 0.52.1 only deer and wolves spawn
  (the owner's, until their simulation is worked on): herds of does, sometimes with one stag (a rule's
  `mix`), and packs of 2–4 wolves, on grass near players (the horse and the chicken are listed, with no
  rule), rolled once per chunk column from the seed;
  they idle and walk between random nearby points on ground they can stand on (no water, no step
  steeper than their `climbRows`/`dropRows`), and go when no player is within 128 m. Server entities,
  sent as `Creatures` to clients that said `CreaturesHello`; drawn with the skinned renderer (a mesh per
  model), idle or walk (run above 3 m/s) by their speed. No damage, hunting or other behaviour yet: the
  open questions are in ADR 0073.

- **Model detail and variants** (0.52.1, ADR 0070 §10–11): every skinned GLB holds one mesh per
  `models.json` `detail` level (decimated, flat shaded); all of them draw `detail.default`'s level,
  60 % since 0.52.5 (the Settings slider removed; `?modeldetail=<id>` overrides it, live). The doe is the deer without antlers (`source.remove`), the wolf the dog
  recoloured (`remap`) at `scale` 1.5 (0.52.5; 2 before). The Model Viewer's detail buttons
  (`?detail=low`) show each level; `?focus=wolf&yaw=90` frames one model from a side.
- **Coats** (0.52.5, ADR 0070 §12): a model's optional `coat` (`models.json`) paints it by body
  region with soft blends (`shared/models/coat.mjs`, run by `import.mjs` or `import.mjs --coat`)
  instead of a colour a face: the wolf's grey saddle, fawn flanks, cream belly and legs, pale muzzle
  and dark tail tip, faces still flat-shaded. Colours are palette references mixed in sRGB, so a
  coat holds blends between palette stops.

- **Idle poses** (WORK_QUEUE item 39): the animals' packs have only idle, walk and run clips, so a
  pose (`graze`, `lookUp`, `earFlick`, `sit`, `lie`: the ecology's idle poses) is data on the model,
  `models.json` `poses`: per pose the joints' turns (degrees, Euler XYZ in each joint's frame) put on
  top of the idle clip, faded in and out over `poseBlendS` (`skinned::blend_pose`; the old pose fades
  out before the next comes in). `gen.mjs` fails an unknown pose name or joint, a bad turn or blend;
  the fixture's two-joint model lies down by data alone. The server sends each herd member's pose
  (`IdlePose`) as the `creatures.poses` capability's part of `Creatures`, after the NPCs' part
  (ARCHITECTURE.md §8); a creature left out stands, a moving one shows none, and older clients get
  neither part. The deer's and the wolf's poses are first guesses tuned by eye.
- **NPCs** (WORK_QUEUE item 38, §11.11): people drawn as the Peasant who wander among the animals.

### 11.7 What is left (next)

- Animal behaviour beyond wandering (ADR 0073's questions); jump, swim and climb clips for the
  player; looks per player (§9.4) as models.
- The tools pack's props in the hand (§11.8); which props become items (the owner's); repainting
  with the painterly textures.
- The **Model Viewer** (`docs/prototypes/model-viewer.html`) plays every model's clips by role; the
  Character Lab stays for the rigid parts until they go.

### 11.8 Props: static models (0.51.24, ADR 0070 §8–9)

The NexusArcadeStudios *3D Low Poly Tools Weapons Containers* pack's 53 models are **props**: static
GLBs in `shared/models/glb/props/`, listed by category in `shared/models/props.json` (tools, weapons,
instruments, containers, tableware, lamps; each category a default length and the sizes allowed),
imported with `node shared/models/import.mjs --props --from <unpacked packs>` (one Blender run,
`blender_props.py`: joined, scaled to the length, centred, the per-face palette remap, the pack's own
colour layers dropped first). `gen.mjs` validates them (one static mesh, palette colours in
`COLOR_0`, the length) and writes `PROPS`; a prop's optional `grip` is where a hand holds it, its optional `handle` the span its handle axis is measured over (from the GLB) and its optional `hold` (scale, roll about the handle) how; props.json `hand` is the fist that holds it, in the rig's hand bone's frame, which the Peasant's `hand.R` maps onto (models.json `hand`, moved 0.52.52 so the fist's centre is in the Peasant's palm; docs/ITEMS.md §1a). The
Model Viewer's **Props** view (`?view=props`) lays them out by category. An inventory item's look may
name one (`look: { "model": … }`): the stone pickaxe (`dwell:stone_pickaxe`, not given to anyone)
proves it, drawn loose and on the hotbar from the prop's triangles. In the hand it shows nothing yet:
the held items are rigid parts with material indices, and a prop needs a part with its own colours.

### 11.9 The Peasant driven by the rig's clips (0.52.35, ADR 0070 amendment)

The owner (2026-11-10): "My shadow isn't lining up with my first person feet and hands … We should use
the existing or slightly modified animations we already setup for our character." Other players and
your shadow are the Peasant **posed from the characters rig's pose**: the same clips, times, blends,
one-shots, swings and held-item turns the rigid body (your own body in first person) and the
animator play (§6), not the Peasant's own idle and walk.

- **Data**: a model's `retarget` in `models.json`: `rig` (a characters rig, `biped`), `root` (the
  mapped bone whose joint takes the clips' root offset) and `bones`: each rig bone → `{ joint, rest }`,
  the skin joint it turns and `rest`, Euler XYZ degrees in the model's space turning the joint's rest
  frame onto the bone's (the Peasant stands in an A pose: its arms `rest` ±32–42° about z; the rig's
  arms and legs hang straight down). `gen.mjs` fails on an unknown rig, bone or joint, a joint mapped
  twice, a bad `rest` or a `root` that is not mapped; the fixture's two-joint model is retargeted by
  data alone.
- **Retarget** (`dwell_models::retarget`): each mapped joint's model-space frame is the bone's turn
  from its rest (`R_b · R_b,rest⁻¹`, in the character's frame, through the model's yaw) on the
  joint's corrected rest (`rest · G_rest`); joints the map leaves out (the Peasant's lower spine,
  shoulders, fingers, toes) keep their rest turn under their parent; the root joint moves by the root
  offset scaled by the two hip heights (crouching lowers the Peasant by its own legs' share). The
  model keeps its own proportions (bone lengths).
- **Use**: `SkinnedDraw::rig_pose` carries the body's animator pose (with the held item's turns);
  `skinned::model_pose` retargets it when the model has a map, else plays the model's own clip for
  the role (the animals, and a model without a map). The held item still sits on the hand joint
  (§11.5), now following the rig's swings.
- **Alignment, as numbers** (tests): over every body clip at sampled times, each hand and foot's
  direction and reach from its shoulder or hip is within 9.2 % of the limb's length of the rig's
  (the worst: a crouch-walk foot); with the Peasant scaled to the rig by hip height, within 13.1 % of
  the height (arms overhead in the swim: the Peasant's shoulders are lower); in the world, on both
  faces, the skinned hand (where a held item is drawn) is within 0.15 m and 5.2° of the rigid body's
  hand bone.
- **Not yet**: the first-person arms play their own view-space clips (`fp_*`, now on the Peasant's
  arm, §11.10), so the arms on screen and the shadow's arms differ by design; the Peasant's proportions differ from the rig's
  (shorter arms, lower shoulders), so a shadow's hand sits up to ~0.15 m from the rigid body's.

### 11.10 Your first-person arms from the Peasant (0.54, WORK_QUEUE item 37)

The owner (2026-11-12): "I thought we were going to swap out the AI generated first person character
model?" Your arm on screen is the Peasant's own right arm, the same sleeve, cuff and hand others see.

- **Data**: a model's `firstPerson` in `models.json`: `joints` (the arm's skin joints: the Peasant's
  `upper_arm.R`, `forearm.R`, `hand.R` and its fingers and thumb) and `weight` (0.5). The generator
  fails on an unknown or repeated joint, a weight outside (0, 1] or a model with no `retarget`.
- **The mesh** (`dwell_models::first_person::arm_triangles`, at load and on a detail change): the
  triangles of the one body mesh whose three vertices each have at least `weight` of their skin
  weight on `joints`, a second index buffer over the body's own vertices (the cut is where the
  shoulder's weights take over). No new vertices: the arm is the body's.
- **The pose** (`first_person::pose`, every frame): the first-person clips' pose (`fp_*`, with the
  held item's turns), its `firstPerson.bones` chain in view space (`arm_transforms`, the anchor, the
  walk bob) turned onto the arm's joints by the model's `retarget` map (§11.9; only the chain's
  bones: the rest of the body keeps its rest). The arm's shoulder joint is put on the chain's first
  bone and the arm scaled so its rest reach (shoulder to hand) is the rig's, so the hand lands where
  the clips were fitted (`clip_probe` stays the source of truth): over every first-person clip the
  Peasant's `hand.R` is within 6 cm of the rigid hand bone (`the_skinned_hand_follows_the_rigid_arms_hand_through_the_swings`).
- **The grip** (`models.json` `grips`, `dwell_models::grip`): hand poses as data (`fist`: the two
  finger joints bent 90° each about their z) and the pose each held item takes (the tools, both axe
  holds and the brush close the fist; a block or a torch sits on the open hand). Put on top of the
  retarget, first person and third alike; `a_fist_closes_round_the_handle_and_an_open_hand_does_not`
  pins the fingertips within 2.5 cm of the handle's line (1.3 cm; 8 cm open).
- **The arm's turn** (`firstPerson.turn`, 40° about view +x): the whole arm turned about the rig's
  hand, so the hand and item stay put and more of the forearm shows across the bottom right. The
  Peasant's green sleeve is short (it ends above the elbow), so it only shows when the clips bring
  the upper arm on screen.
- **Drawing**: the skinned pipeline in the arms pass (its frame group, the cleared depth), the
  joints through `arms_frame`; the held item on the Peasant's hand by `models.json` `hand`, as on
  another player's body (§11.5). Since 0.54 the item is put on the skinned hand as it is, in first
  and third person: the hand already carries the item's turns from the retarget (they were applied
  twice before, the axe 50° off the rig's hand; `another_players_item_is_turned_once_on_the_skinned_hand`). `?fparms=rigid` (`setRigidArms`) draws the old rigid arms and the old rigid
  body (§5.1) together instead, a dev switch for comparison; the rigid parts stay in
  `characters.json` for it.

### 11.11 Wandering NPCs (WORK_QUEUE item 38, 2026-11-12)

The owner (2026-11-12): "wandering NPCs. They'll use the same player character model." Answers: wander,
idle (look around, sit), turn to look at a nearby player, step aside when bumped — no talking or trading
yet; a few near players by a data rule (count, spacing, biomes), simulated only nearby, like the
animals; colour variations of the Peasant per NPC by palette remaps, seeded, as data. Later the same day:
"Wandering NPCs will get swords" (item 35's swordplay): a held item slot by data, a disposition (neutral
by default) and a combat hook; the combat AI waits for the sword mechanic.

- **Data**: an NPC is a creature in `shared/creatures/creatures.json` with an `npc` block (the villager,
  model `peasant`): `idles` (`pose` from the fixed vocabulary `stand`, `look`, `sit`; `weight`;
  `seconds`; a `sit` idle's `seat`: `on` `ground`, the fixed vocabulary's one kind for now, and `levelM`), `lookAtM` and `turnDegPerS`, `bumpM` and `sidestepM`, `held` (an item of
  `shared/items/items.json`, none for the villager until the sword is an item), `disposition`
  (`neutral`), `combat` (`none` or `fightBack`), `colours`: per clothes part (`shirt`, `trousers`,
  `hat`) the palette ramp the Peasant's mesh has (`from`) and the ramps one is picked from (`to`), and
  `appearance` (BUGS.md #152): its skin and hair from a set of `shared/creatures/appearance.json` — a
  skin tone picked by weight (ten, light to deep, `#rrggbb`), then a hair colour from that tone's own
  weighted list. The whole skin part takes the one tone, keeping only the set's `shade` share (0.25) of
  the mesh's own shading inside it (the skin_tan neck and jaw), so face, neck, arms and hands match;
  the remap's second row's w carries that share to the shader. The spawn rule is a creature rule with
  `spacingM` (no group within that of another of its kind) and `biomes` (biome names). `gen.mjs`
  validates the poses, ramps, items and biomes; `fixtures/npcs.json`'s `test:person` is a kind added by
  data alone. Which ramp of the Peasant's mesh is which part is a first guess from its colours (the
  ramps by vertex count: `hair_brown` 942, `skin_fair` 908, `wool_green` 564, `skin_brown` 501,
  `flint` 440): prototype data to tune by eye.
- **Server** (`dwell_sim::creatures`): idle in a pose picked by weight; while idle, turn toward the
  nearest player within `lookAtM`, else hold its heading (looking around is the `look` clip's scan; before
  item 38's clips the whole body swept ±60° over 4 s, sliding on its feet); sitting only where its sit
  idle's `seat` holds (`Seat::holds`: on the ground, the columns `levelM` round it at its feet's row, no
  step or drop; else it stands for that idle, and stands up if the ground beside it goes); a player or another NPC
  within `bumpM` sends it `sidestepM` away (to its side when right on top); `Creatures::attacked` turns
  a `fightBack` NPC on its attacker for its `fight.giveUpS` (each strike starts it again). **Fighting
  with a sword** (round 2 of WORK_QUEUE item 35; `npc.fight`, `Creatures::step_fights`): while the
  player it fights winds up a weapon swing it raises its block in a stance by its `stance` rule
  (`counter`: the one that blocks that swing, `GuardDef::counter`; `random`), lowered otherwise; while
  the player recovers, within `strikeWithinM` and its `cooldownS` over, it swings back in its stance
  (attacking drops its block) and the server resolves the blow against the player's raised block
  (blocked recoils the NPC); a blow past the block **hurts the player** (WORK_QUEUE item 38: the weapon's
  `damage`, cause `Weapon`, a `knockbackMps`/`liftMps` push; none in creative). The
  villager is 4 rows (2 m) tall since round 2: at 2 rows a level slash at eye height passed over it. Each NPC's `variant` is seeded from the world seed and
  its spawn cell; `npc_colours(def, variant)` picks one `to` per part, deterministically.
- **Wire**: `Creatures` as before, plus, for a client with the `creatures.npcs` capability, its NPCs'
  part (id, kind, pose, variant; ARCHITECTURE.md §8). Older clients draw a plain Peasant.
- **Swordplay** (the `weapons.clash` capability, ARCHITECTURE.md "Weapons"): the player's block, raised by
  holding Place with a weapon (past the weapon's `guard.raiseAfterS`; a tap still turns the stance), shows
  the stance's raised pose: `guard.stances.*.raisedPose` names a **role** (`guard_level`,
  `guard_vertical`), each character's clips give it (shared/characters: `biped_guard_*` in `clips`,
  `fp_guard_*` in `firstPerson.clips`, layer `hold`), and the animator lays it over the gait in place
  of the hold while no swing plays (`MoveInput::guard`; attacking drops the block; a character without
  the role shows its hold). Your arms and your body take `Game::guard_pose`; other players' and NPCs'
  raised guards arrive as `Swordplay` guards (`Game::remote_guards`) and are drawn by the same roles
  (`swordplay::guard_role` from the weapon in hand: `Bodies::guards` for players, `NpcLook::guard`
  for NPCs, laid over `npc_rig_pose` before the item's turns). The clash's sparks and sound play at
  the clash's point (`Game::on_clash`). The level raise is fitted with `clip_probe --fit`; the probe
  poses a guard role through `MoveInput::guard`, as the game does. An NPC's own swing reaches clients
  with the `npcs.swings` capability: its NPC part's pose is 3 (level) or 4 (vertical) while it swings
  (`NPC_STRIKE_POSES`), and the client plays the rig's `chop_level` or `chop_vertical` for it
  (`creatures::npc_role`).
- **Part maps** (BUGS.md #96, WORK_QUEUE item 43; `shared/models/parts.mjs`, models.json `parts`): which
  part each vertex of a model's full mesh (`detail_0`) belongs to, a file a model
  (`shared/models/parts/peasant.json`: `parts` the names, at most 6; `vertices` one character a vertex,
  `0` none, `k` the k-th part; `seed` the rules that made the first painting). The vertices are the
  source of truth; the Model Part Painter (`docs/prototypes/model-part-painter.html`, item 43) paints
  them by hand. `--seed` paints from rules (the
  vertex's mesh island nearest a point, its colour's nearest palette ramp, its skin weight on joints,
  its height; the first rule matching wins): the Peasant's hat and hair are islands of their own, the
  skin (`skin_fair`, `skin_tan`), shirt (`wool_green`, `leaf`) and trousers (`flint`) by colour on the
  body; the boots, belt and collar are no part and keep their colours. Each lower detail level takes
  its parts from the full mesh (a triangle votes with its corners and centre, each the part of the
  nearest full-mesh vertex of its colour). `gen.mjs` checks the file (names, every vertex a known part,
  as many as the mesh has, every NPC colour part a part of its model) and writes each level's parts
  into the model's table (`ModelData::parts`, `dwell_models::Parts`). `--render` draws the part map to
  front, side and back PNGs (a colour a part) for checking it without the game; `--stats` counts the
  vertices of each part at each level.
- **Repaint** (models.json `repaint`, shared/models/coat.mjs `applyRepaint`): a part of a model's mesh
  given a palette ramp of its own: each vertex of `part` coloured with a stop of `from` takes the same
  stop of `to`. The Peasant's hat is hair_brown in the pack, so it becomes `wool_yellow` (owner,
  2026-11-12: "Hat gets its own colours"); the hair's fringe, caught by the first repaint (by height,
  to 0.54.171), takes `hair_brown` back. `import.mjs --coat` applies it to the checked-in GLB with no
  packs needed (re-seeding the part map if a re-import changed the mesh), and gen.mjs fails when the
  GLB isn't repainted.
- **Idle poses' `$drop`** (§11.6, models.json `poses`): metres the whole body is lowered while posed, for
  a sitting or lying animal, since joint turns can't bring the hips down. It is blended in with the
  pose (`Grip::drop`, render/skinned.rs). The wolf's skeleton: `spine.004` is the hips, `spine`…`spine.003`
  the tail, and `spine.005`…`spine.008` the chest and neck to `scull`.
- **Hints**: the line shown while a tool is held is its kind's (shared/tools `hints`: `{ <kind>:
  { level, vertical } }`, every kind a tool uses needs one; `dwell_protocol::chopping::hint`).
- **Client** (`dwell-client` `creatures.rs`): `CreatureView::npc` holds the NPC's colours (from its
  kind's data and variant) and held item; its role is its speed's while moving, else `look` or `sit`
  (the Peasant has neither clip yet, so they play its fallback, idle).
- **Drawn** (2026-11-12): `render::characters::creature_draw` turns a creature into its skinned draw
  and what its hand shows. An NPC's colours become a **remap by part** (`dwell_models::part_remap`:
  per part of its model's part map, the model ramp's base and the picked ramp's base, sRGB, by name
  from `RAMP_BASES`, which `shared/models/gen.mjs` writes from `shared/textures/palette.json`; at most
  `MAX_REMAP` 9 parts: the clothes, skin and hair, and the four places of the rings' pattern, §11.14), sent per body in the skinned instance block after the light (`remap` rows, a
  pair a part). Each vertex carries its part in its colour's alpha byte (`skinned::vertex_bytes`), and
  the vertex shader gives a remapped part's vertex the new base at its shade of the old (luminance over
  the old base's; `dwell_models::recolour` mirrors it), so the Peasant's skin_tan neck and the hair's
  shading follow the variant too. To 0.54.171 the remap matched colours, so whatever shared a
  ramp with a part took its colour (BUGS.md #96). Its `held` item is drawn as a player's
  is, on the Peasant's `hand.R` (§11.5), in the item's tool's level hold (`sword`), the fist closed
  on it (`grips`). Animals, and NPCs from servers without the NPC part, draw as modelled.
  `an_npc_is_drawn_in_its_variants_colours_with_its_sword_in_its_fist` pins it (both faces).
  `__dwell.creatures()` marks NPCs (`npc`).
- **Posed from the rig** (round 2): an NPC is posed as other players are (§11.9), from the
  characters rig's clip for its role (`npc_rig_pose`: idle, walk, sprint; a role the rig has no clip
  for, `look` and `sit`, plays idle), looped at a phase of its own, its held item's hold on top, so the
  sword sits in its fist as in a player's.
- **The vertices carry sRGB colours** (BUGS.md #96): the GLBs' `COLOR_0` is linear (glTF), and the
  skinned shader reads its vertex colour as sRGB bytes; to 0.54.171 the linear values went in
  as they were, so every skinned model drew darker than its palette and the dark ramps near black
  (a skin_deep villager's face at a sixteenth of its brightness: "jet black"). `vertex_bytes` now
  encodes them through the sRGB curve (`dwell_models::linear_to_srgb`), so a model draws its palette's
  colours. `every_villager_variant_draws_its_face_in_its_skin_and_its_hair_in_its_hair` (render/skinned.rs)
  pins it: at every detail level and 64 variants, the face (the head's front at nose height) draws the
  variant's skin at its shade and as bright as the ramp, the back of the head its hair, no head vertex
  is clothes and the hat is only its brim and crown.
- **Dev**: `__dwell.spawnHerd(kind, size?, offset?)` (a local world) puts a far record of a deer
  herd (`'deer'`) or a wolf pack (`'wolf'`) of `size` head (5) `offset` m (12) along +x from the
  player, fed and rested; the near ecology brings it in as individuals on its next tick, posed by
  its `near.idles` (`Server::spawn_group_dev`; for filming the animals' poses, §11.6).
- **Dev**: `__dwell.spawnNpcs(n, radius?, variant?)` (a local world) puts `n` villagers (≤ 16) in a
  ring round the player, each its own variant (`Server::spawn_npcs_dev`).
- **Not yet**: sit and look-around clips (the rig has none); the NPC's raised guard and swings drawn
  from the server's fight (item 35).

- **Sit and look-around clips** (WORK_QUEUE item 38, 2026-11-13): the roles `sit` and `look` the client plays
  for an NPC's poses (`creatures::npc_role`), in `characters.json` (`biped_sit`, `biped_look`, base layer,
  played on the Peasant through the retarget map as every NPC clip). **Sitting on the ground** where it stands
  (not on a block's edge: no seat search or path to one yet; a later `seat` `on` value): the seat, the heels and
  the left hand behind it on the ground, the left leg out, the right knee up with the right forearm (and the
  sword, upright) over it, breathing; 4 s. **Looking around**: standing still, the head (±55°) and chest (±20°)
  scanning left, a pause, through the middle to the right, a pause, back; 10 s. Checked with `clip_probe` (an
  NPC role is posed as the game poses it, `npc_rig_pose`; the point `<bone>_ahead`, 0.3 m ahead of a bone, shows
  a turn as a path): sheets `docs/clip_probe/npc_sit.svg`, `npc_look.svg`; tests (`clip_probe::defeat_tests`,
  both faces): the seat, ankles and left hand at the ground, the legs out ahead, the right knee up, the sword
  clear of the ground; the head scanning past 60° each way under 60°/s, the hips and feet still. The ground
  test (`gen.test.mjs`, the lowest point within 6 cm of the ground) covers the sit as every grounded clip.
  Not yet: a sit-down and stand-up (the pose changes with the clips' 0.4 s `blend` where the animator plays
  them; an NPC's role switches directly, `npc_rig_pose`).

### 11.12 Your own body from the Peasant (0.54, WORK_QUEUE item 37)

The owner (2026-11-12): "Im noticing my hands look like the new model, but my legs/body doesn't?
What's up with that?" Looking down or sliding you now see the Peasant's own trousers, boots and
tunic, the body others see and your shadow casts.

- **Data**: `models.json` `firstPerson.body`: `hide` (skin joints: the Peasant's neck and head
  `spine.004`–`spine.006`, so its hat and hair, and the left arm `upper_arm.L` down: the owner's
  "never two pairs") and `weight` (0.5). The generator fails on an unknown joint, one listed twice
  (the arm's `firstPerson.joints` are hidden already) or a weight outside (0, 1]; the fixture's
  two-joint model draws a body by data alone (`a_fixture_models_body_is_cut_by_data_alone`).
- **The mesh** (`dwell_models::first_person::body_triangles`, at load and on a detail change): the
  body mesh less every triangle with a vertex that has at least `weight` of its skin weight on
  `hide` or on the first-person arm's joints: a third index buffer over the body's vertices, the
  arms view's arm and it sharing no triangle (the head and hat are 40 % of the Peasant).
- **The pose**: the rig's pose your shadow plays (the same clips, times, swings and held-item
  turns, through the retarget map, §11.9); no grip and no held item (the arms view holds it).
- **Where it stands**: as the rigid body does (§5.1): on your feet, turned to your yaw, leaned back
  from its soles by `own::keep_clear` (`back`, `lookDown`, `clear`) over its kept vertices
  skinned on the CPU in the body's frame (`skinned::own_joints`), so the same on both faces;
  fragments within `near` past the near plane discarded (the instance's `light.z`).
- **Tests** (`render::characters` `own_body`, `both_faces!`): the §5.1 sweep (every clip and swing,
  the pitch −90°…90°, the eye a step low and easing out of a crouch) at every detail level: no
  triangle within 0.13 m of the eye (the nearest 0.166 m), at most 21 % of the screen covered
  (crouch-walking, looking straight up), the feet in view looking down; the lowest vertex within
  8 cm of the ground under the eye and of the rigid body's, standing, walking, crouched and sliding
  (`your_skinned_bodys_feet_are_the_rigs_height_below_the_eye`).
- **Differs from the rigid body**: the Peasant's legs are shorter than the rig's, so sliding its
  feet reach less far ahead and come into view from 30° down (the rigid legs' from 15°). The in-game
  look is to be checked on a GPU.

### 11.13 Defeat: the kneel and the stand (WORK_QUEUE item 55, 2026-11-13)

The owner (2026-11-13): "Can you setup a kneeling animation for my human characters. Head down, hand
on sword hilt, sword in the ground. And a stand too." / "This is their 'defeat' animation. Humans
won't die in this game (general design rule)" (§1a). Answers: after the kneel they respawn at the
nearest resurrection shrine, where the stand plays; players and NPCs alike; with no sword in hand
they kneel without one, the hand on the knee.

- **Clips (data)**: the characters' roles `kneel`, `kneel_sword`, `stand`, `stand_sword` (§6's table;
  `shared/characters/characters.json`, played on the Peasant through the retarget map, §11.9). The
  kneel is a one-shot held at its end; each stand plays once and hands over to idle (the armed one
  ends on `biped_hold`'s arm, so the hold takes over without a jump). The sword is **drawn back to
  hand**, not sheathed: it rises out of the ground with the stand. Fitted with `clip_probe`: the
  armed kneel's arm by `clip_probe kneel_sword --item dwell:sword --body --fit 1.3/0.1,0.82,0.55/0.1,0,0.6`
  (`fit_at`: a defeat role is fitted on its own kneeling body, not the rest pose), the legs and body
  by forward kinematics from the rig's bones; the probe takes body-only roles (`clip_probe kneel
  --item none --part hand_r,shin_r,head_bone --svg …`; the top, side and front views then show the
  body from its feet). Tests (`clip_probe::defeat_tests`, both faces through `place_frame`): the
  grip 0.7–1 m up and ahead of the knee, the sword's tip within 6 cm of the ground and the blade
  upright, the left knee down and the right up, the head bowed over 45°; unarmed, the right hand
  within 15 cm of the raised knee; each stand from kneeling to standing, the sword back in hand.
- **The animator** (`dwell_characters::animator`): `MoveInput::defeat` (`Defeat::Kneel` or
  `Stand`) and `armed` (a weapon in hand: `Held::is_weapon`, a tool of kind `Weapon`) pick the role
  by the names in `dwell_protocol::defeat::ROLES`; no hold layer, raised guard, look or foot
  planting is laid over a defeat role (`is_defeat_role`).
- **Data** (`shared/defeat/defeat.json`, `shared/defeat/gen.mjs` → `dwell_protocol::defeat`):
  `kneelS` (4 s on the knee), `fadeS` (1 s to black, and back in after the stand), `standS` (1.4 s:
  at least every stand clip), the four roles, the `camera` (`backM` 3.2, `upM` 1.5, `pitchDeg` −20,
  `easeS` 0.8) and per-character overrides by name (`dwell:villager` kneels 5 s). The generator
  fails a role a biped character has no clip for, a looping kneel, a stand longer than `standS`, an
  unknown field or name, or a value out of range.
- **The server** (`dwell-sim` `server.rs` `kill`): at 0 health the player's body leaves the physics
  and its snapshots carry it `DEAD` (on the wire, now *defeated*) where it fell, with the facing it
  knelt with; it **keeps everything** it carries (owner, 2026-11-13: "Keep everything", Guild Wars
  style): the hotbar, the inventory, the held slot and the wallet stay on it through the kneel and the
  stand, in every mode and on every grid, and nothing drops (a held sword is seen planted). After `kneelS + fadeS` (`defeat_ticks`) it
  stands up at the shrine nearest where it fell (SHRINES.md §5). An NPC hurt to 0 health
  (`Creatures::hurt`: `Hurt::defeated`, no drops, not removed) kneels still and unhurt for its kind's
  kneel and fade, then the server stands it up whole at the stand point of the shrine nearest where
  it fell, on that face (`take_stand_ups`, `stand_at`, `npc_stand_point`; where none is near, where it
  knelt), still for `standS`, then wandering. An NPC standing up at a far shrine is despawned there
  like any creature with no player near: its **own shrine respawn**, not a despawn-and-respawn.
- **The wire** (additive): a defeated player needs nothing new (the `DEAD` flag, now with the yaw it
  knelt with, which older clients ignore). A defeated NPC is sent pose 5 (kneeling) or 6 (standing
  up; `NPC_DEFEAT_POSES`) to a client with the `humans.defeat` capability, and pose 0 to one without
  (its decode refuses a pose past 4).
- **The client**: other players defeated play the kneel where they fell (`bodies::defeat_input`) and
  the stand for `STAND_S` once they appear at the shrine; NPCs play the role of their pose from the
  pose's start (`npc_role`, `CreatureView::pose_s`). Your own defeat: the camera eases out from your
  eyes to third person over the kneeling body (`defeat_camera`, on the face the body is on), the
  view fades to black over `fadeS` after `kneelS` (`Game::defeat_fade`, the HUD's `#defeat-fade`),
  and at the shrine you stand up in third person, input held (no move, jump or crouch), as the view
  fades back in; then first person again. The HUD says "Defeated — you will rise at the nearest
  shrine…". The old lying body (`place_frame`'s `dead`) is gone.
- **Not yet**: the stand's facing at the shrine is the look's (SHRINES.md §9); a sheathe on the back.

### 11.14 Decor: the eyes, the hat's band, the waist ring (WORK_QUEUE item 43, 2026-11-13)

A model's `decor` (models.json, `shared/models/decor.mjs`) is applied by the importer's `--coat` step after
`repaint`, to every detail level; `gen.mjs` fails when the checked-in GLB isn't as `--coat` leaves it.

- **Pieces** (`kind: "piece"`): small flat quads **added as geometry**, for features smaller than a face of
  the mesh (the Peasant's face is ~10 triangles at 60 %, so painted eyes are lost). Each is laid on each
  level's own surface where a ray along `facing` hits it, `lift` off it, skinned wholly to `joint`. The
  added vertices follow the mesh's own; the primitive's `extras.decor` counts them so a second run replaces
  them, and the part map lists them with no part. The Peasant's eyes: a dark quad and a pale glint a side
  on `spine.006` (16 vertices a level). First person hides them with the head. A piece is placed by `at`
  (with `mirror`) or by `faces`: lists of the full mesh's triangle ids (`detail_0`, primitive 0, the Model Part
  Painter's numbering, each list joined by shared edges), each list's area-weighted centre cast along `facing`
  onto every level, an anchor at -x flipping u as `mirror` does. The Peasant's eyes are the owner's picks
  (2026-11-14): `faces: [[808, 809], [1518, 1519]]`, a quad each side of the nose (x ±0.061, y 1.463).
- **Bands**: a ring of alternating colours round the vertical axis, by height and radius (and a part). By
  `segments` (equal sectors) or `order: true` (the facets sorted round the ring take the colours in turn:
  strict alternation on irregular triangles); `span` drops tall facets (no spikes), `outer` keeps only the
  outermost. The Peasant's hat band: the hat part inside r 0.19 m (the crown; the brim is beyond), y
  1.555–1.635, no facet taller than 0.1 m. The waist ring: the outermost facets at the belt's height, no taller
  than 0.12 m (60 % and 100 % show a ring round the sides and back; the front's facets at 60 % are tall, so
  none is painted there; at 35 % the waist is a few short facets and at 20 % none). An ordered band holds a
  whole number of its sequence round the ring (the narrowest facets left over join the segment before them; a
  ring shorter than one sequence is left unpainted), so the sequence never meets itself at the seam.
- **Band parts** (2026-11-13, owner: "losing the colorful waist of the shirt patterns. I want those back, but
  cleaner … a colorful day of the dead Mexico kind of vibes"): a band's `parts` puts each place of its
  sequence in a part of its own (the Peasant's `pattern_1`..`pattern_4`, in the part map's names but on no
  vertex of its own; `gen.mjs` puts them on the facets each band paints, at every level, `decorParts`). So
  the shirt's and hat's recolour (§11.11) no longer repaint the rings (to 0.63.x the waist ring sat in the
  shirt part and the band in the hat's, and read as light and dark of the clothes). Both rings run four
  places, painted wool_red, brass, wool_blue, wool_green in the GLB (what the player's own model shows).
- **The villager's pattern** (`shared/creatures/patterns.json`, creatures.json `npc.pattern`): a set of
  patterns, each a sequence of 2 to 4 colours round the ring (`#rrggbb`, its length dividing the ring's
  places, no colour next to itself; a 3-colour pattern is a 4-long sequence like a b c b) and the clothes
  bases it `pairs` with (per clothes part). An NPC picks a pattern by weight from its seed
  (`dwell_sim::creatures::npc_pattern`), then its clothes from the pattern's pairs (a part it pairs; any
  other from its own `to`), and each place takes its colour flat (shade 0). The `fiesta` set: magenta,
  marigold, turquoise, sun yellow, lime, violet, scarlet and a bone white, paired with plain linen, canvas,
  dark or straw clothes. A fixture set (`fixtures/patterns.json`) is picked by data alone in a test.
- **Fills** (`kind: "fill"`): one colour over the facets of a part in a height and radius range. The
  Peasant's crown above the brim (r under 0.19 m, from y 1.5) is filled with the hat's ramp before the band
  is painted, so the crown above the band is one colour at every level (the pack's brass and bark triangles,
  and the first band's tall facets reaching up the crown, are gone): owner, 2026-11-13, "the hat tops have
  some color artifacts, not just above the brim".
