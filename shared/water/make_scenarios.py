#!/usr/bin/env python3
"""Makes the water behaviour suite's scenarios (docs/WATER_BEHAVIOUR_SUITE.md) in shared/water/scenarios/: each a
scene (docs/THEATER_MODE.md §6.3) with an `expect` block. Helpers: box (a block over [along, height, across] m), air,
rim (a wall round an area), pour (a spring for a while), reg (a check's region). Add a scenario with a scene(...) call
and run `python3 shared/water/make_scenarios.py`, then `cargo test -p dwell-sim --release --test water_behaviour --
--nocapture` (DWELL_WATER_ONLY=<name> for one). The JSON files are the data the runner reads; this script makes them."""
import json
import os
import sys

OUT = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(os.path.abspath(__file__)), "scenarios")

L = 576.0
ST, DI, SA = "dwell:stone", "dwell:dirt", "dwell:sand"
def scene(name, desc, comment, terrain_block, boxes, events, expect, clock="real", sinks=None):
    s = {"$comment": comment, "formatVersion": 1, "name": name, "description": desc,
         "world": "flat", "face": "a", "origin": [0, 0], "axis": "+z", "waterClock": clock,
         "terrain": {"kind": "level", "landM": L, "surface": terrain_block, "under": terrain_block,
                     "rock": ST, "clearM": 8},
         "boxes": boxes, "events": events, "expect": expect}
    if sinks: s["sinks"] = sinks
    open(os.path.join(OUT, name + ".json"), "w").write(json.dumps(s, indent=2) + "\n")
def box(a, b, block, **k):
    d = {"from": a, "to": b, "block": block}; d.update(k); return d
def air(a, b): return box(a, b, "dwell:air")
def reg(a, b): return {"from": a, "to": b}
def pour(at_s, at, r, for_s, vol=None, rate=None):
    e = {"atS": at_s, "do": "pour", "at": at, "radiusM": r, "forS": for_s}
    e["volumeM3" if vol is not None else "rateM3s"] = vol if vol is not None else rate
    return e
def rim(u0, v0, u1, v1, top, block=ST):
    # a wall one metre thick round [u0,u1) x [v0,v1), from the land to `top`
    return [box([u0-1, L, v0-1], [u1+1, top, v0], block), box([u0-1, L, v1], [u1+1, top, v1+1], block),
            box([u0-1, L, v0], [u0, top, v1], block), box([u1, L, v0], [u1+1, top, v1], block)]
C = lambda c: {"check": "conserved", "tolM3": 1e-3}

# --- Dump and settle
scene("dump_pit", "1 m3 poured into a 4 x 4 m stone pit settles level at 6.25 cm and sleeps.",
 "Water behaviour suite (docs/WATER_BEHAVIOUR_SUITE.md), dump and settle: a 4 x 4 x 2 m pit carved into stone land; 1 m3 poured into it over 2 s. It should settle level at 1/16 m = 6.25 cm, keep every drop and fall asleep (a minute is ample for a 4 m pit).",
 ST, [air([0, L-2, 0], [4, L, 4])], [pour(0, [2, L+1, 2], 1.5, 2, vol=1)],
 {"runS": 60, "checks": [C(0),
   {"check": "level", "region": reg([0, 0], [4, 4]), "atS": 60, "bandM": 0.005, "label": "settled level"},
   {"check": "at", "region": reg([0, 0], [4, 4]), "atS": 60, "depthM": [0.0615, 0.0635], "label": "6.25 cm deep"},
   {"check": "asleep", "region": reg([0, 0], [4, 4]), "byS": 60, "label": "asleep within 60 s"}]})
scene("dump_flat_rock", "10 m3 poured onto a walled 32 x 32 m stone floor spreads to a level 9.8 mm sheet.",
 "Dump and settle: 10 m3 poured over 5 s onto the middle of a 32 x 32 m stone floor walled 0.5 m high. It should spread to an even sheet 10 / 1024 m = 9.8 mm deep, keep every drop and come to rest.",
 ST, [box([0, L-1, 0], [32, L, 32], ST)] + rim(0, 0, 32, 32, L+0.5), [pour(0, [16, L+1, 16], 2, 5, vol=10)],
 {"runS": 120, "checks": [C(0),
   {"check": "at", "region": reg([0, 0], [32, 32]), "atS": 120, "waterM3": [9.9, 10.01], "minDepthM": 0.0001, "label": "all 10 m3 on the floor"},
   {"check": "level", "region": reg([0, 0], [32, 32]), "atS": 120, "bandM": 0.002, "minDepthM": 0.0001, "label": "spread level"},
   {"check": "asleep", "region": reg([0, 0], [32, 32]), "byS": 120, "label": "at rest"}]})
scene("dump_basin_gap", "A stone basin with a gap 2 m below its rim drains to the gap's floor, no lower.",
 "Dump and settle: an 8 x 8 m basin 4 m deep in stone; a 1 m gap in its +u wall with its floor 2 m below the land leads along a channel into a deep pit. 150 m3 poured in (2.34 m deep) should drain through the gap until the basin stands at the gap's floor, 2 m deep (128 m3), and no lower.",
 ST, [air([0, L-4, 0], [8, L, 8]), air([8, L-2, 3], [20, L, 4]), air([20, L-12, 0], [28, L, 8])],
 [pour(0, [4, L+1, 4], 3, 10, vol=150)],
 {"runS": 120, "checks": [C(0),
   {"check": "at", "region": reg([0, 0], [8, 8]), "atS": 120, "depthM": [1.97, 2.03], "label": "basin at the gap's floor (2 m)"},
   {"check": "level", "region": reg([0, 0], [8, 8]), "atS": 120, "bandM": 0.01, "label": "basin level"}]})

# --- Flow downhill
steps = [air([0, L-10, 0], [24, L+2, 8])]
for i in range(16):
    steps.append(box([i, L-10, 0], [i+1, L - 0.5*i, 8], ST, ramp="ramp", facing="south"))
steps.append(box([16, L-10, 0], [24, L-8, 8], ST))
scene("slope_runoff", "Water poured at the top of a 1-in-2 stone slope runs to the foot; the slope stays dry.",
 "Flow downhill: a 16 m stone slope falling 1 in 2 (gentle ramps, 0.5 m a metre) into an 8 x 8 m flat foot 8 m below the top. 5 m3 poured at the top over 5 s should all run down: the slope dry (no column over 5 mm) and the foot holding the 5 m3 (Manning on a 1-in-2 slope: a sheet a few mm deep runs at well over 1 m/s, so a minute is ample).",
 ST, steps, [pour(0, [0.5, L+1, 4], 0.5, 5, vol=5)],
 {"runS": 60, "checks": [C(0),
   {"check": "dry", "region": reg([1, 0], [15, 8]), "atS": 60, "minDepthM": 0.005, "label": "slope dry"},
   {"check": "at", "region": reg([16, 0], [24, 8]), "atS": 60, "waterM3": [4.75, 5.01], "minDepthM": 0.0001, "label": "foot holds the 5 m3"}]})
scene("cliff_ledges", "Run-off over a cliff with three 1 m ledges reaches the floor; the ledges end dry (bug #265).",
 "Flow downhill, BUGS.md #265 (water piling up on a cliffside): a stone cliff 20 m high with ledges 1 m wide at 15, 10 and 5 m and an 8 m floor at its foot. 5 m3 poured on its 1 m wide top over 5 s should run off the edge; the ledges should end dry (no column over 5 mm) and the floor hold nearly all of it.",
 ST, [air([0, L-20, 0], [20, L+2, 8]), box([0, L-20, 0], [4, L, 8], ST), box([4, L-20, 0], [5, L-5, 8], ST),
      box([5, L-20, 0], [6, L-10, 8], ST), box([6, L-20, 0], [7, L-15, 8], ST), box([7, L-21, 0], [20, L-20, 8], ST)],
 [pour(0, [3.5, L+1, 4], 0.5, 5, vol=5)],
 {"runS": 90, "checks": [C(0),
   {"check": "dry", "region": reg([4, 0], [7, 8]), "atS": 90, "minDepthM": 0.005, "label": "ledges dry"},
   {"check": "at", "region": reg([7, 0], [20, 8]), "atS": 90, "waterM3": [4.5, 5.01], "minDepthM": 0.0001, "label": "floor holds 90 %+"}]})
st = [air([0, L-6, 0], [16, L+2, 6])]
for i in range(5):
    st.append(box([2*i, L-6, 0], [2*i+2, L - i, 6], ST))
st.append(box([10, L-7, 0], [16, L-6, 6], ST))
scene("stairs", "Water poured down five 1 m stone steps drains each step into the floor below.",
 "Flow downhill: five stone steps 1 m high and 2 m deep down to a 6 m floor. 3 m3 poured on the top step over 3 s should fall step to step; every step should drain (no column over 5 mm) and the floor hold nearly all of it.",
 ST, st, [pour(0, [1.5, L+1, 3.5], 0.5, 3, vol=3)],
 {"runS": 60, "checks": [C(0),
   {"check": "dry", "region": reg([0, 0], [10, 6]), "atS": 60, "minDepthM": 0.005, "label": "steps drain"},
   {"check": "at", "region": reg([10, 0], [16, 6]), "atS": 60, "waterM3": [2.7, 3.01], "minDepthM": 0.0001, "label": "floor holds 90 %+"}]})
ch = [air([0, L-12, 0], [30, L+2, 2])]
for i in range(20):
    ch.append(box([i, L-12, 0], [i+1, L - 0.5*i, 2], ST, ramp="ramp", facing="south"))
ch.append(box([20, L-12, 0], [30, L-11, 2], ST))
scene("channel_speed", "A steady 0.5 m3/s down a 2 m wide 1-in-2 chute runs at Manning's speed (about 3.8 m/s).",
 "Flow downhill: a stone chute 2 m wide falling 1 in 2 for 20 m, fed 0.5 m3/s at its head, a sink at its foot. Manning (n 0.03, flow.json; hydrology channels.md) on a wide channel: q = 0.25 m2/s, h = (q n / sqrt S)^(3/5) = 6.5 cm, v = q / h = 3.8 m/s; checked within 25 %.",
 ST, ch, [pour(0, [0.5, L+1, 1], 0.5, 120, rate=0.5)],
 {"runS": 60, "checks": [C(0),
   {"check": "speed", "region": reg([8, 0], [12, 2]), "atS": 60, "ms": [2.87, 4.78], "label": "Manning speed mid-chute"}]},
 sinks=[{"at": [28, 1], "radiusM": 2}])

# --- Multilayer flow
scene("aqueduct_over_river", "A trough of still water crosses over a flowing river; each keeps its own water.",
 "Multilayer flow (owner: \"multilayer flow tests (aquaduct over river)\"): a river channel 2 m wide and 2 m deep in stone along u, fed 0.5 m3/s and drained at its end; a closed stone trough 2 m wide crosses over it on its slab 1 m above the land, holding 4 m3. The trough should keep its 4 m3 and the river should run under it. Known: the grid holds one surface per column (BUGS.md #248).",
 ST, [air([0, L-2, 3], [30, L, 5]), box([13, L, -4], [17, L+1, 12], ST), box([13, L+1, -4], [14, L+2, 12], ST),
      box([16, L+1, -4], [17, L+2, 12], ST), box([14, L+1, -4], [16, L+2, -3], ST), box([14, L+1, 11], [16, L+2, 12], ST)],
 [pour(0, [15, L+2, 4], 1.5, 4, vol=4), pour(0, [1, L, 4], 0.5, 120, rate=0.5)],
 {"runS": 60, "checks": [C(0),
   {"check": "at", "region": reg([14, -3], [16, 3]), "atS": 60, "waterM3": [1.4, 1.6], "label": "trough keeps its water (the part off the river)"},
   {"check": "speed", "region": reg([14, 3], [16, 5]), "atS": 60, "ms": [0.05, 10], "label": "river runs under the trough"},
   {"check": "at", "region": reg([20, 3], [26, 5]), "atS": 60, "waterM3": [0.1, 100], "label": "river reaches past the trough"}]},
 sinks=[{"at": [29, 4], "radiusM": 1}])
scene("pipe_through_dam", "A reservoir drains through a 1 m pipe under solid rock into a pit beyond.",
 "Multilayer flow: an 8 x 8 m reservoir 6 m deep and a pit beyond it, joined by a 1 x 1 m pipe through the rock at the reservoir's floor (rock over it to the land). 100 m3 poured in should drain through the pipe into the pit, leaving the reservoir nearly empty. Known: the grid holds one surface per column (BUGS.md #248), and a pipe is water under a floor.",
 ST, [air([0, L-6, 0], [8, L, 8]), air([8, L-6, 3], [16, L-5, 4]), air([16, L-12, 0], [24, L, 8])],
 [pour(0, [4, L+1, 4], 3, 10, vol=100)],
 {"runS": 90, "checks": [C(0),
   {"check": "at", "region": reg([16, 0], [24, 8]), "atS": 90, "waterM3": [90, 100.01], "label": "pit takes the reservoir's water"},
   {"check": "at", "region": reg([0, 0], [8, 8]), "atS": 90, "waterM3": [0, 8], "label": "reservoir drained to the pipe"}]})
scene("cave_under_channel", "Water in a channel over a sealed cave stays in the channel; the cave stays dry.",
 "Multilayer flow: a channel 2 m wide and 2 m deep in stone with 10 m3 in it, a cave 3 m high 3 m under it (rock between). The channel should keep its 10 m3 and the cave stay dry, since nothing opens between them.",
 ST, [air([0, L-2, 3], [20, L, 5]), box([-1, L-2, 3], [0, L, 5], ST), air([0, L-8, 0], [20, L-5, 8])],
 [pour(0, [10, L+1, 4], 1, 5, vol=10)],
 {"runS": 60, "checks": [C(0),
   {"check": "at", "region": reg([0, 3], [20, 5]), "atS": 60, "waterM3": [9.9, 10.01], "label": "channel keeps its 10 m3"}]})

# --- Soak and run-off (the game clock: a play second is 72 water s, so hours pass in a minute)
G = 72.0
def soak_scene(name, block, desc, comment, checks):
    scene(name, desc, comment, block,
          [box([-1, L-2, -1], [5, L, 5], block)] + rim(0, 0, 4, 4, L+0.5),
          [pour(0, [2, L+1, 2], 1.5, G, vol=0.96)], {"runS": checks[-1]["atS"], "checks": [C(0)] + checks}, clock="game")
soak_scene("soak_dirt", DI, "6 cm of water standing on dirt soaks in at 20 mm/h until its 40 mm capacity is full.",
 "Soak and run-off: 0.96 m3 (60 mm) poured onto a 4 x 4 m dirt floor walled 0.5 m high; the game clock (72 water s a play s). Dirt soaks 20 mm/h to a 40 mm capacity (flow.json soils; hydrology soil-and-infiltration.md): after 25 play s (half an hour) 10 mm is in the soil, 50 mm still stands; after 150 play s (3 h) the soil is full at 40 mm and 20 mm stands. Within 25 %.",
 [{"check": "soil", "region": reg([0, 0], [4, 4]), "atS": 25, "mm": [7.5, 12.5], "label": "10 mm soaked at 0.5 h"},
  {"check": "at", "region": reg([0, 0], [4, 4]), "atS": 25, "depthM": [0.045, 0.055], "label": "50 mm standing at 0.5 h"},
  {"check": "soil", "region": reg([0, 0], [4, 4]), "atS": 150, "mm": [36, 40.5], "label": "40 mm full at 3 h"}])
soak_scene("soak_sand", SA, "6 cm of water on sand soaks in at 120 mm/h until its 25 mm capacity is full.",
 "Soak and run-off: as soak_dirt on sand: 120 mm/h to 25 mm (flow.json). After 5 play s (6 min) 12 mm is in; after 60 play s (1.2 h) the soil is full at 25 mm and 35 mm stands. Within 25 %.",
 [{"check": "soil", "region": reg([0, 0], [4, 4]), "atS": 5, "mm": [9, 15], "label": "12 mm soaked at 6 min"},
  {"check": "soil", "region": reg([0, 0], [4, 4]), "atS": 60, "mm": [22.5, 25.5], "label": "25 mm full at 1.2 h"},
  {"check": "at", "region": reg([0, 0], [4, 4]), "atS": 60, "depthM": [0.03, 0.04], "label": "35 mm standing at 1.2 h"}])
soak_scene("soak_rock", ST, "Water standing on rock never soaks in.",
 "Soak and run-off (owner: \"Water should not soak into rock at all.\"): as soak_dirt on stone. The soil stays at 0 and all 60 mm stands (evaporation from open water aside).",
 [{"check": "soil", "region": reg([0, 0], [4, 4]), "atS": 60, "mm": [0, 0], "label": "no soil water in rock"},
  {"check": "at", "region": reg([0, 0], [4, 4]), "atS": 60, "depthM": [0.055, 0.0605], "label": "the 60 mm stands"}])
rs = [air([0, L-10, 0], [24, L+2, 8])]
for i in range(16):
    rs.append(box([i, L-10, 0], [i+1, L - 0.5*i, 8], DI, ramp="ramp", facing="south"))
rs.append(box([16, L-10, 0], [24, L-8, 8], ST))
scene("rain_on_dirt_slope", "Rain at 60 mm/h on a dirt slope fills its soil and the excess runs off to the foot.",
 "Soak and run-off: a 16 x 8 m dirt slope falling 1 in 2 to a stone foot, rained on at 60 mm/h (a pour spread over the slope: 0.06 / 3600 x 128 m2 = 0.00213 m3/s) for 2 water hours, the game clock. Dirt takes 20 mm/h to 40 mm, so after 2 h (100 play s) its soil is full at 40 mm and the rest, 120 - 40 = 80 mm over 128 m2 = 10 m3, has run off to the foot. Within 25 %.",
 DI, rs, [pour(0, [8, L+1, 4], 9, 7200, rate=0.06/3600*128)],
 {"runS": 100, "checks": [C(0),
   {"check": "soil", "region": reg([0, 0], [16, 8]), "atS": 100, "mm": [30, 40.5], "label": "slope soil full (40 mm)"},
   {"check": "at", "region": reg([16, 0], [24, 8]), "atS": 100, "waterM3": [7.5, 12.5], "minDepthM": 0.0001, "label": "10 m3 ran off to the foot"}]}, clock="game")
scene("drying_dirt", "Water soaked into dirt dries slowly by evaporation, in every loaded column.",
 "Soak and run-off, BUGS.md #265 (the drying gap): 0.1 m3 (6 mm) poured on a 4 x 4 m dirt floor soaks in within half an hour; then the soil dries by evaporation. Real evaporation is a few mm a day (hydrology evaporation.md: ~3-5 mm/day): after 4 water hours (200 play s) about 5.5 mm should remain. Within 25 %.",
 DI, [box([-1, L-2, -1], [5, L, 5], DI)] + rim(0, 0, 4, 4, L+0.5), [pour(0, [2, L+1, 2], 1.5, 72, vol=0.1)],
 {"runS": 200, "checks": [C(0),
   {"check": "soil", "region": reg([0, 0], [4, 4]), "atS": 200, "mm": [4.1, 6.9], "label": "about 5.5 mm left after 4 h"}]}, clock="game")
print("ok", len(os.listdir(OUT)))
