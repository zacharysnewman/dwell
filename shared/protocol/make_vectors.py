#!/usr/bin/env python3
"""Reference encoder for protocol golden vectors (independent of the Rust codec).

Writes shared/protocol/vectors.txt. Each line is `<name> <hex>`; names starting with `!` are
malformed inputs that every decoder must reject. The field values used here are mirrored in the
Rust codec's tests (crates/dwell-protocol/tests/vectors.rs).
"""
import json
import struct
from pathlib import Path

here = Path(__file__).parent
c = json.loads((here / "constants.json").read_text())
T = c["messageTypes"]


def s(text: str) -> bytes:
    b = text.encode("utf-8")
    return struct.pack("<H", len(b)) + b


B = c["inputButtons"]
CF = c["controllerFlags"]
SF = c["slideFlags"]
PF = c["playerFlags"]
PS = c["playerStates"]
HI = c["heldItem"]
SW = c["swingFlags"]
SK = c["swingKinds"]
GK = c["groundKinds"]
EK = c["playerEventKinds"]
DC = c["damageCauses"]


def f32s(*values: float) -> bytes:
    return struct.pack("<" + "f" * len(values), *values)


def f64s(*values: float) -> bytes:
    return struct.pack("<" + "d" * len(values), *values)


def posfix(*values: float) -> bytes:
    # i32 in 1/positionFixedScale m, nearest (halves up); these test values are exact.
    scale = c["world"]["positionFixedScale"]
    return struct.pack("<" + "i" * len(values), *(int(v * scale) for v in values))


def f16s(*values: float) -> bytes:
    return struct.pack("<" + "e" * len(values), *values)


def input_frame(seq, mx, my, buttons, yaw, pitch):
    return struct.pack("<IbbHhh", seq, mx, my, buttons, yaw, pitch)


def controller(flags, ladder=None, released=None, slide=(0, 0)):
    out = struct.pack("<B", flags)
    out += f32s(1.5, -2.25, 0.5, 0.0, 2.0, -2.25, 3.0, 0.0, -1.0, 0.25)
    out += struct.pack("<BHBBB", GK["Player"], 7, 11, 5, 2)
    # The sprint slide (protocol v15): slideFlags, then the cooldown in ticks.
    out += struct.pack("<BB", *slide)
    if ladder is not None:
        out += struct.pack("<iii", *ladder)
    if released is not None:
        out += struct.pack("<ii", *released)
    return out


def snapshot_local(flags, health, state, ctrl, input_buffer=0, knockback=0):
    # pos64: a position near the rim of the 8,192 km world keeps its millimetres.
    return (f64s(8191999.125, 0.9, -3.25) + f32s(5.0, -0.5, 0.0)
            + struct.pack("<BBBBI", flags, health, state, input_buffer, knockback) + ctrl)


PLAYER_INPUT = (
    struct.pack("<BIB", T["PlayerInput"], 300, 2)
    + input_frame(41, 127, -127, B["jump"] | B["run"], -16384, 32767)
    # Flight speed level 39 (the highest) in the buttons' flySpeed bits.
    + input_frame(42, 0, 90, B["crouch"] | B["fly"] | (39 << c["players"]["flySpeedShift"]), 12345, -100)
)
SNAPSHOT = (
    struct.pack("<BII", T["PhysicsSnapshot"], 603, 42)
    + snapshot_local(
        PF["grounded"] | PF["climbing"], 87, PS["Climbing"],
        controller(CF["grounded"] | CF["climbing"] | CF["hasReleased"], (-5, 64, 1000000), (-5, 7),
                   slide=(SF["active"], 29)),
        input_buffer=3, knockback=40,
    )
    + struct.pack("<B", 2)
    + struct.pack("<H", 3) + posfix(1.0, 2.0, 3.0) + f16s(0.5, -8.0, 0.000061035156)
    + struct.pack("<hhBB", 16384, -8192, PS["Running"], PF["grounded"])
    # v17: held (a block state, the brush bit) and the last swing (count, break/place).
    + struct.pack("<HB", HI["brush"] | 300, SW["place"] | 5)
    + struct.pack("<H", 9) + posfix(-1.0, 0.00390625, 8192000.5) + f16s(65504.0, -0.0, 1.0)
    + struct.pack("<hhBB", 0, 0, PS["Swimming"], PF["swimming"] | PF["dead"])
    + struct.pack("<HB", 0, 0)
    # v20: the falling pieces: id, posfix, rotation (each × 32767 as i16), velocity and spin (f16).
    + struct.pack("<B", 1)
    + struct.pack("<I", 7) + posfix(10.5, 40.25, -3.5)
    + struct.pack("<hhhh", 0, 0, -23170, 23170)
    + f16s(0.5, -9.75, 0.0) + f16s(0.0, 0.0, 1.5)
)
SNAPSHOT_MIN = (
    struct.pack("<BII", T["PhysicsSnapshot"], 3, 0)
    + snapshot_local(0, 100, PS["Idle"], controller(0))
    + struct.pack("<B", 0)
    + struct.pack("<B", 0)
)
# v20 (docs/FELLING.md): a piece begins to fall: id, origin (pos64), rotation (f32 × 4), carriers,
# its cells (offset i16 × 3, state u16), carriers first.
ENTITY_SPAWN = (
    struct.pack("<BI", T["EntitySpawn"], 7)
    + f64s(10.5, 40.25, -3.5)
    + f32s(0.0, 0.0, 0.0, 1.0)
    + struct.pack("<B", 1)  # kind (protocol v21): built
    + struct.pack("<HH", 2, 3)
    + struct.pack("<hhhH", 0, 0, 0, 20)
    + struct.pack("<hhhH", 0, 1, 0, 20)
    + struct.pack("<hhhH", -1, 1, 2, 21)
)
def body_edit_request(body, cell, face, action, material=None):
    out = struct.pack("<BIhhhBB", T["BodyEditRequest"], body, *cell, face, action)
    return out + (struct.pack("<H", material) if material is not None else b"")


BODY_EDIT = (
    struct.pack("<BIH", T["BodyEdit"], 9, 2)
    + struct.pack("<hhhH", 0, 3, 0, 0)
    + struct.pack("<hhhH", -2, 1, 5, 20)
)
EVENT_HEAD = lambda kind: struct.pack("<BBHII", T["PlayerEvent"], kind, 5, 1200, 77)

CF_ = c["chunkForms"]
N = c["chunkSize"]


def chunk_layered(x, y, z):
    """Test chunk "layered": stone below y 10, grass at 10, one leaves voxel, one id 300."""
    if (x, y, z) == (3, 20, 7):
        return 17
    if (x, y, z) == (31, 31, 31):
        return 300
    return 2 if y < 10 else 4 if y == 10 else 0


def chunk_wide(x, y, z):
    """Test chunk "wide": 300 distinct materials on the bottom layer (u16 palette indices)."""
    return (x + N * z) % 300 + 1 if y == 0 else 0


def varint(v):
    out = b""
    while v >= 0x80:
        out += bytes([(v & 0x7F) | 0x80])
        v >>= 7
    return out + bytes([v])


def chunk_voxels(material):
    """Palette + RLE in layer order (x fastest, then z, then y)."""
    wire = [material(x, y, z) for y in range(N) for z in range(N) for x in range(N)]
    palette = list(dict.fromkeys(wire))
    wide = len(palette) > 256
    out = struct.pack("<H", len(palette)) + b"".join(struct.pack("<H", m) for m in palette)
    i = 0
    while i < len(wire):
        j = i
        while j < len(wire) and wire[j] == wire[i]:
            j += 1
        idx = palette.index(wire[i])
        out += varint(j - i) + (struct.pack("<H", idx) if wide else bytes([idx]))
        i = j
    return out


def chunk_head(form, coord, revision):
    return struct.pack("<BBiiiI", T["ChunkData"], form, *coord, revision)


EXPLICIT = chunk_head(CF_["Explicit"], (-1, 2, 70000), 5) + chunk_voxels(chunk_layered)
PAL1 = chunk_head(CF_["Explicit"], (0, 0, 0), 1) + struct.pack("<HH", 1, 2)

BA = c["blockEditActions"]
VR = c["voxelModificationReasons"]


def block_edit(action, cell, face, material=None, rows=1, down=False, piece=True):
    out = struct.pack("<BBiiiB", T["BlockEditRequest"], action, *cell, face)
    if material is not None:
        out += struct.pack("<H", material)
    # The piece (docs/ITEMS.md): rows in the low bits, down the top bit.
    return out + (struct.pack("<B", rows | (0x80 if down else 0)) if piece else b"")


def voxel_modification(reason, tick, chunks):
    """chunks: [(coord, newRevision, [(localIndex, material), ...]), ...]"""
    out = struct.pack("<BBIH", T["VoxelModification"], reason, tick, len(chunks))
    for coord, revision, changes in chunks:
        out += struct.pack("<iiiIH", *coord, revision, len(changes))
        out += b"".join(struct.pack("<HH", i, m) for i, m in changes)
    return out


VOXEL_MOD = voxel_modification(VR["Edit"], 4242, [
    ((-1, 2, 256000), 7, [(0, 0), (32767, 300)]),
    ((5, -64, -3), 1, [(1 | (2 << 5) | (3 << 10), 16)]),
])

RO = c["regionEditOps"]


def region_head(op, lo, size):
    return struct.pack("<BBiiiBBB", T["RegionEdit"], op, *lo, *size)


def region_cells(cells):
    """Palette + RLE of a box's states, already in layer order (x fastest, then z, then y)."""
    palette = list(dict.fromkeys(cells))
    out = struct.pack("<H", len(palette)) + b"".join(struct.pack("<H", m) for m in palette)
    i = 0
    while i < len(cells):
        j = i
        while j < len(cells) and cells[j] == cells[i]:
            j += 1
        out += varint(j - i) + bytes([palette.index(cells[i])])
        i = j
    return out


# A 2 × 3 × 2 paste (x, y, z): a stone floor, a ladder (state 4) on one wall, air above.
PASTE_SIZE = (2, 3, 2)
PASTE_CELLS = [1, 1, 1, 1, 4, 0, 4, 0, 0, 0, 0, 0]
REGION_PASTE = region_head(RO["Paste"], (-3, 70, 8191990), PASTE_SIZE) + region_cells(PASTE_CELLS)
# A brush stroke's paste (BRUSHES.md): cells it leaves alone are `keep` (0xFFFF), a palette entry
# like any state; only servers that announce the `brushes` Welcome flag take it.
KEEP = c["regionEdit"]["keep"]
REGION_PASTE_KEEP = region_head(RO["Paste"], (4, 1, -2), (3, 1, 1)) + region_cells([KEEP, 2, KEEP])

LF = c["lodForms"]
LOD_PAD = c["lod"]["sectionCells"] + 2


def lod_cell(x, y, z):
    """Test LOD section "strata" (cells −1..32 with the apron): bedrock under the section, stone,
    a grass layer, water in one corner above it, an apron column of leaves at x = −1."""
    if y == -1:
        return 1
    if x == -1 and z == 5:
        return 17
    return 2 if y < 12 else 4 if y == 12 else 10 if y < 16 and x > 20 else 0


def lod_cells(cell):
    """Palette + RLE over the 34³ cells, already in layer order (x fastest, then z, then y)."""
    r = range(-1, LOD_PAD - 1)
    wire = [cell(x, y, z) for y in r for z in r for x in r]
    palette = list(dict.fromkeys(wire))
    out = struct.pack("<H", len(palette)) + b"".join(struct.pack("<H", m) for m in palette)
    i = 0
    while i < len(wire):
        j = i
        while j < len(wire) and wire[j] == wire[i]:
            j += 1
        out += varint(j - i) + bytes([palette.index(wire[i])])
        i = j
    return out


def lod_index(flags, entries):
    out = struct.pack("<BBI", T["LodIndex"], flags, len(entries))
    return out + b"".join(struct.pack("<iiiI", *e) for e in entries)


def lod_update(entries):
    out = struct.pack("<BH", T["LodIndexUpdate"], len(entries))
    return out + b"".join(struct.pack("<iiiI", *e) for e in entries)


def lod_fine(entries):
    out = struct.pack("<BH", T["LodFineUpdate"], len(entries))
    return out + b"".join(struct.pack("<BiiiI", level, *s, rev) for level, s, rev in entries)


def springs(entries):
    out = struct.pack("<BH", T["Springs"], len(entries))
    return out + b"".join(struct.pack("<Bdddf", sink, *at, rate) for sink, at, rate in entries)


def spring_adjust(i, up):
    return struct.pack("<BHB", T["SpringAdjust"], i, up)


def lod_request(sections):
    out = struct.pack("<BB", T["LodRequest"], len(sections))
    return out + b"".join(struct.pack("<BiiiI", level, *s, known) for level, s, known in sections)


def lod_head(form, level, section, revision):
    return struct.pack("<BBBiiiI", T["LodData"], form, level, *section, revision)


LOD_EXPLICIT = lod_head(LF["Explicit"], 1, (131072, 32, 131071), 42) + lod_cells(lod_cell)

PK = bytes(range(32))
NONCE = bytes(range(0xA0, 0xC0))
SIG = bytes((i * 3) & 0xFF for i in range(64))
BINDING = bytes(range(0x10, 0x30))

vectors = {
    "datagram_ping": struct.pack("<BId", T["DatagramPing"], 0x01020304, 1234.5),
    "datagram_pong": struct.pack("<BIdI", T["DatagramPong"], 7, 0.25, 600),
    # WaterCurrents (Phase 53 G3a): u8 face, i32 cx, i32 cz, 256 columns of (i8 x, i8 z) in 0.05 m/s.
    "water_currents": struct.pack("<BBii", T["WaterCurrents"], 1, -3, 7)
    + b"".join(struct.pack("<bb", (i % 11) - 5, -(i % 7)) for i in range(256)),
    "status_request": struct.pack("<B", T["StatusRequest"]),
    "status_response": struct.pack("<BH", T["StatusResponse"], 1)
    + s("Dwell Test")
    + s("héllo ✓")
    + struct.pack("<HHB", 3, 8, 1),
    "client_hello": struct.pack("<BH", T["ClientHello"], 1) + s("0.1.0") + PK + s("Zack"),
    "challenge": struct.pack("<B", T["Challenge"]) + NONCE,
    "client_auth": struct.pack("<B", T["ClientAuth"]) + SIG,
    "welcome": struct.pack("<BHQIIiiiBQ", T["Welcome"], 42, 0x0123456789ABCDEF, 7, 123456,
                           -3, 2, 1000000, c["welcomeFlags"]["flight"], 0x160E5FFD3CC97380),
    "reject": struct.pack("<BB", T["Reject"], c["rejectReasons"]["ProtocolVersion"])
    + s("Server runs protocol 2"),
    "ping": struct.pack("<BId", T["Ping"], 9, 1000.0),
    "pong": struct.pack("<BIdId", T["Pong"], 9, 1000.0, 60, 5000.125),
    "auth_transcript": c["authDomainTag"].encode() + NONCE + BINDING + PK,
    "player_input": PLAYER_INPUT,
    "physics_snapshot": SNAPSHOT,
    "physics_snapshot_min": SNAPSHOT_MIN,
    # WORK_QUEUE item 17: to a client that said SwingHello, the snapshot ends with each remote's
    # swing kind (u8 count, the remotes' own, then a u8 each), here a level chop and plain.
    "physics_snapshot_swing_kinds": SNAPSHOT
    + struct.pack("<BBB", 2, SK["ChopLevel"], SK["Plain"]),
    "physics_snapshot_min_swing_kinds": SNAPSHOT_MIN + struct.pack("<B", 0),
    "swing_hello": struct.pack("<B", T["SwingHello"]),
    "entity_spawn": ENTITY_SPAWN,
    "entity_despawn": struct.pack("<BI", T["EntityDespawn"], 7),
    "body_edit_request_break": body_edit_request(9, (0, 3, -1), 5, BA["Break"]),
    "body_edit_request_place": body_edit_request(9, (-2, 1, 5), 2, BA["Place"], 20),
    "body_edit": BODY_EDIT,
    "player_event_knockback": EVENT_HEAD(EK["Knockback"]) + f32s(0.0, 14.0, -0.5),
    "player_event_damage": EVENT_HEAD(EK["Damage"]) + struct.pack("<BB", 17, DC["Fall"]),
    "player_event_death": EVENT_HEAD(EK["Death"]) + struct.pack("<B", DC["Crush"]),
    "player_event_respawn": EVENT_HEAD(EK["Respawn"]) + f64s(7999488.5, 12.0, -0.25),
    "worldgen_check": struct.pack("<BQ", T["WorldgenCheck"], 0xFEDCBA9876543210),
    "chunk_data_generated": chunk_head(CF_["Generated"], (4, -2, -9), 0),
    "chunk_data_air": chunk_head(CF_["Air"], (256000, 191, -3), 0),
    "chunk_data_explicit": EXPLICIT,
    "chunk_data_explicit_wide": chunk_head(CF_["Explicit"], (1, 1, 1), 3)
    + chunk_voxels(chunk_wide),
    "chunk_data_explicit_solid": PAL1 + varint(N ** 3) + b"\x00",
    "held_item_brush": struct.pack("<BH", T["HeldItem"], HI["brush"] | 4),
    "held_item_empty": struct.pack("<BH", T["HeldItem"], 0),
    "host_status_paused": struct.pack("<BB", T["HostStatus"], c["hostStates"]["Paused"]),
    "host_status_resumed": struct.pack("<BB", T["HostStatus"], c["hostStates"]["Resumed"]),
    "reject_server_closing": struct.pack("<BB", T["Reject"], c["rejectReasons"]["ServerClosing"])
    + s("The host stopped hosting."),
    "chunk_unload": struct.pack("<BH", T["ChunkUnload"], 2)
    + struct.pack("<iiiiii", 1, 2, 3, -4, -5, 2000000),
    "block_edit_break": block_edit(BA["Break"], (8191999, -2048, -12), 3),
    "block_edit_place": block_edit(BA["Place"], (-7, 64, 3), 4, 16),
    "block_edit_place_piece": block_edit(BA["Place"], (5, -3, 9), 0, 16, rows=2, down=True),
    "region_edit_fill": region_head(RO["Fill"], (-8191999, -2048, 12), (32, 1, 7))
    + struct.pack("<H", 3),
    "region_edit_hollow": region_head(RO["Hollow"], (0, 5, -1), (3, 4, 5)) + struct.pack("<H", 0),
    "region_edit_replace": region_head(RO["Replace"], (10, -20, 30), (1, 32, 2))
    + struct.pack("<HH", 2, 6),
    "region_edit_paste": REGION_PASTE,
    # A saved structure's placement (STRUCTURES.md §9): Paste's body under its own op, sent only to a
    # server that announced the `structures.place` capability.
    "region_edit_structure": region_head(RO["Structure"], (-3, 70, 8191990), PASTE_SIZE)
    + region_cells(PASTE_CELLS),
    "region_edit_paste_keep": REGION_PASTE_KEEP,
    "voxel_modification": VOXEL_MOD,
    "chunk_resync": struct.pack("<BH", T["ChunkResync"], 2)
    + struct.pack("<iiiiii", 0, -1, 2, 256000, 191, -256000),
    "chunk_request": struct.pack("<BH", T["ChunkRequest"], 2)
    + struct.pack("<iiiiii", 3, 0, -4, -250000, -64, 250000),
    "lod_index": lod_index(1, [(1024, 1023, 1023, 7), (0, 1024, 2047, 4000000000)]),
    "lod_index_empty": lod_index(1, []),
    "lod_index_part": lod_index(0, [(-5, 1022, 3, 1)]),
    "lod_index_update": lod_update([(5, 1024, 6, 9)]),
    "springs": springs([(0, (12.5, 580.25, -40.0), 4.0), (1, (30.0, 571.5, 2.5), float("nan"))]),
    "springs_empty": springs([]),
    "spring_adjust": spring_adjust(1, 1),
    "lod_fine_update": lod_fine([(1, (8192, 8195, 8192), 12), (7, (64, 65, 63), 3)]),
    "lod_request": lod_request([(3, (-4, 17, 8), 0), (12, (0, 0, 0), 12)]),
    "lod_data_generated": lod_head(LF["Generated"], 5, (100, 3, -2), 0),
    "lod_data_unchanged": lod_head(LF["Unchanged"], 12, (1, 0, 2), 77),
    "lod_data_explicit": LOD_EXPLICIT,
}


# Registry sync (ADR 0038): a registry payload (format 1) of air and a two-state block, with a
# shape the Rust build lacks, and BlockRegistry messages carrying parts of it.
def payload_fields(fields):
    return struct.pack("<B", len(fields)) + b"".join(
        struct.pack("<BH", t, len(b)) + b for t, b in fields
    )


def rules(flags, occupancy, shape, density, facing, climb):
    return [(1, struct.pack("<I", flags)), (2, struct.pack("<BH", occupancy, shape)),
            (3, f32s(density)), (4, struct.pack("<B", facing)), (5, f32s(climb))]


AIR_FIELDS = rules(0, 0, 0, 0.0, 0, 1.0) + [(0x81, s("cube")), (0x82, struct.pack("<If", 0, 0.0))]


def lamp(lit):
    return rules(1 | 32, 1, 1, 1200.0, 2, 1.0) + [
        (0x81, s("cube")),
        (0x82, struct.pack("<If", 0xFFCC00 if lit else 0x806600, 1.0)),
        (0x83, s("lamp") + s("lamp") + s("lamp")),
    ]


REGISTRY_PAYLOAD = (
    struct.pack("<H", 1)
    + struct.pack("<H", 2) + struct.pack("<H", 0) + struct.pack("<H", 3) + bytes([1, 2, 3])
    + struct.pack("<H", 1) + s("dwell:water")
    + struct.pack("<H", 2)
    + s("dwell:air") + struct.pack("<HB", 0, 0) + payload_fields(AIR_FIELDS)
    + s("test:lamp") + struct.pack("<HB", 1, 1) + s("lit") + struct.pack("<B", 2) + s("false") + s("true")
    + payload_fields(lamp(False)) + payload_fields(lamp(True))
)


def block_registry(part, parts, data):
    return struct.pack("<BHHI", T["BlockRegistry"], part, parts, len(data)) + data


vectors["registry_payload"] = REGISTRY_PAYLOAD
vectors["block_registry"] = block_registry(0, 1, REGISTRY_PAYLOAD)


# EditAck (edit prediction, protocol v16): u32 through, u16 count, count u32 rejected (ascending).
def edit_ack(through, rejected):
    return struct.pack("<BIH", T["EditAck"], through, len(rejected)) + b"".join(
        struct.pack("<I", r) for r in rejected
    )


# WorldSettings (protocol v22): u8 field count, each u8 tag, u16 length, bytes; the clock (tag 1:
# f32 day s, f32 night s, f32 start hour), the water speed (0x81: f32), and an optional field a
# newer build added (0x9f), which this build passes on.
def world_settings(fields):
    out = struct.pack("<BB", T["WorldSettings"], len(fields))
    for tag, data in fields:
        out += struct.pack("<BH", tag, len(data)) + data
    return out


vectors["world_settings"] = world_settings(
    [(0x01, f32s(800.0, 400.0, 7.0)), (0x81, f32s(1.0)), (0x9F, b"\x01\x02")]
)
vectors["block_registry_part"] = block_registry(1, 2, REGISTRY_PAYLOAD[40:])


# Capabilities (ARCHITECTURE.md §8.3): u8 count, each name a u16 length and UTF-8. The server's in an
# optional WorldSettings field (0x85, the join's), the client's answer as its own message.
def capabilities(names):
    out = struct.pack("<B", len(names))
    for n in names:
        b = n.encode()
        out += struct.pack("<H", len(b)) + b
    return out


CAPS = capabilities(["structures.place", "mymod:wet"])
vectors["capabilities"] = struct.pack("<B", T["Capabilities"]) + CAPS
vectors["capabilities_none"] = struct.pack("<B", T["Capabilities"]) + capabilities([])
vectors["world_settings_capabilities"] = world_settings(
    [(0x01, f32s(800.0, 400.0, 7.0)), (0x81, f32s(1.0)), (0x85, CAPS)]
)
# TheaterViewpoint (docs/THEATER_MODE.md §7): u8 0 (cleared) or 1 then three f64.
vectors["theater_viewpoint"] = struct.pack("<BBddd", T["TheaterViewpoint"], 1, 1200.5, 96.25, -40.0)
vectors["theater_viewpoint_cleared"] = struct.pack("<BB", T["TheaterViewpoint"], 0)
# BodyHold (shared/physics/bodies.json `hold`): the body's id, u32.
vectors["body_hold"] = struct.pack("<BI", T["BodyHold"], 70001)
# Markers (WORK_QUEUE item 53, docs/MAP_MARKERS.md): u8 version 1, u16 count, each u32 id, str icon,
# u8 r g b, str label, u8 face, three f32 (face-local), str auto kind ("" the player's own).
def marker(mid, icon, rgb, label, face, pos, auto):
    return struct.pack("<I", mid) + s(icon) + bytes(rgb) + s(label) + struct.pack("<B", face) + f32s(*pos) + s(auto)


MARKERS = (
    struct.pack("<BBH", T["Markers"], 1, 2)
    + marker(1, "home", (0xE8, 0x32, 0x2A), "Base", 0, (12.5, 70.0, -3.0), "")
    + marker(7, "skull", (0xF4, 0xF1, 0xEA), "Last death", 1, (-40.0, 66.5, 900.25), "death")
)
vectors["markers"] = MARKERS
vectors["markers_none"] = struct.pack("<BBH", T["Markers"], 1, 0)
vectors["edit_ack"] = edit_ack(7, [])
vectors["edit_ack_rejected"] = edit_ack(0x01020304, [2, 0x01020303, 0x01020304])

malformed = {
    "!empty": b"",
    "!unknown_type": bytes([0xEE]),
    "!truncated_ping": vectors["ping"][:-1],
    "!trailing_byte": vectors["welcome"] + b"\x00",
    # The swing kinds' count must be the remotes' (2), and nothing may follow them but the grid
    # (`grid.frames`: a byte, 0 home, then nothing).
    "!swing_kinds_count": SNAPSHOT + struct.pack("<BB", 1, SK["ChopLevel"]),
    "!swing_kinds_trailing": SNAPSHOT + struct.pack("<BBBBB", 2, 1, 0, 0, 0),
    "!bad_utf8": struct.pack("<BH", T["ClientHello"], 1)
    + struct.pack("<H", 2) + b"\xC3\x28" + PK + s("Zack"),
    "!name_too_long": struct.pack("<BH", T["ClientHello"], 1)
    + s("0.1.0") + PK + s("x" * (c["limits"]["displayNameMaxBytes"] + 1)),
    "!bad_reject_reason": struct.pack("<BB", T["Reject"], 0) + s("x"),
    "!input_count_zero": struct.pack("<BIB", T["PlayerInput"], 0, 0),
    "!input_count_five": struct.pack("<BIB", T["PlayerInput"], 0, 5)
    + input_frame(1, 0, 0, 0, 0, 0) * 5,
    "!input_unknown_button": struct.pack("<BIB", T["PlayerInput"], 0, 1)
    + input_frame(1, 0, 0, 0x400, 0, 0),  # the first bit past flySpeed
    "!snapshot_bad_state": SNAPSHOT_MIN[:9 + 38] + b"\x63" + SNAPSHOT_MIN[9 + 39:],
    "!snapshot_truncated_remote": SNAPSHOT[:-1],
    "!snapshot_no_pieces_count": SNAPSHOT_MIN[:-1],
    "!entity_spawn_truncated": ENTITY_SPAWN[:-1],
    "!entity_spawn_too_many_carriers": ENTITY_SPAWN[:1 + 4 + 24 + 16 + 1] + struct.pack("<HH", 4, 3) + ENTITY_SPAWN[1 + 4 + 24 + 16 + 1 + 4:],
    "!body_edit_request_bad_face": body_edit_request(9, (0, 0, 0), 6, BA["Break"]),
    "!body_edit_request_place_no_material": body_edit_request(9, (0, 0, 0), 2, BA["Place"]),
    "!body_edit_truncated": BODY_EDIT[:-1],
    "!body_edit_too_many": struct.pack("<BIH", T["BodyEdit"], 9, 4097),
    "!snapshot_missing_ladder": SNAPSHOT_MIN[:9 + 44] + bytes([CF["climbing"]]) + SNAPSHOT_MIN[9 + 45:],
    "!snapshot_position_nan": SNAPSHOT_MIN[:9] + f64s(float("nan")) + SNAPSHOT_MIN[9 + 8:],
    "!respawn_out_of_range": EVENT_HEAD(EK["Respawn"]) + f64s(4e7, 0.0, 0.0),
    "!event_bad_kind": EVENT_HEAD(0) + f32s(0, 0, 0),
    "!event_bad_cause": EVENT_HEAD(EK["Damage"]) + struct.pack("<BB", 1, 0),
    "!chunk_bad_form": chunk_head(3, (0, 0, 0), 0),
    "!chunk_air_payload": chunk_head(CF_["Air"], (0, 0, 0), 0) + b"\x00",
    "!chunk_generated_payload": chunk_head(CF_["Generated"], (0, 0, 0), 0) + b"\x00",
    "!chunk_empty_palette": chunk_head(CF_["Explicit"], (0, 0, 0), 0) + struct.pack("<H", 0),
    "!chunk_short": PAL1 + varint(N ** 3 - 1) + b"\x00",
    "!chunk_overrun": PAL1 + varint(N ** 3 - 1) + b"\x00" + varint(2) + b"\x00",
    "!chunk_zero_run": PAL1 + varint(0) + b"\x00" + varint(N ** 3) + b"\x00",
    "!chunk_bad_index": PAL1 + varint(N ** 3) + b"\x01",
    "!chunk_overlong_varint": PAL1 + b"\x81\x00" + b"\x00" + varint(N ** 3 - 1) + b"\x00",
    "!chunk_truncated": EXPLICIT[:-1],
    "!unload_empty": struct.pack("<BH", T["ChunkUnload"], 0),
    "!host_status_zero": struct.pack("<BB", T["HostStatus"], 0),
    "!host_status_unknown": struct.pack("<BB", T["HostStatus"], 3),
    "!host_status_truncated": struct.pack("<B", T["HostStatus"]),
    "!block_edit_bad_action": block_edit(3, (0, 0, 0), 0),
    "!block_edit_bad_face": block_edit(BA["Break"], (0, 0, 0), 6),
    "!block_edit_break_material": block_edit(BA["Break"], (0, 0, 0), 0, 2),
    "!block_edit_place_no_material": block_edit(BA["Place"], (0, 0, 0), 0),
    "!block_edit_no_piece": block_edit(BA["Break"], (0, 0, 0), 0, piece=False),
    "!block_edit_place_no_rows": block_edit(BA["Place"], (0, 0, 0), 0, 16, rows=0),
    "!block_edit_place_too_tall": block_edit(BA["Place"], (0, 0, 0), 0, 16, rows=3),
    "!region_edit_bad_op": region_head(0, (0, 0, 0), (1, 1, 1)) + struct.pack("<H", 1),
    "!edit_ack_past_through": edit_ack(3, [4]),
    "!edit_ack_zero": edit_ack(3, [0]),
    "!edit_ack_unsorted": edit_ack(9, [5, 2]),
    "!edit_ack_truncated": edit_ack(9, [1, 2])[:-2],
    "!edit_ack_too_many": struct.pack("<BIH", T["EditAck"], 99999, c["limits"]["maxEditAckRejected"] + 1)
    + b"".join(struct.pack("<I", i + 1) for i in range(c["limits"]["maxEditAckRejected"] + 1)),
    "!region_edit_unknown_op": region_head(max(RO.values()) + 1, (0, 0, 0), (1, 1, 1))
    + struct.pack("<H", 1),
    "!region_edit_empty_side": region_head(RO["Fill"], (0, 0, 0), (1, 0, 1)) + struct.pack("<H", 1),
    "!region_edit_side_too_long": region_head(RO["Fill"], (0, 0, 0), (1, c["regionEdit"]["maxSide"] + 1, 1))
    + struct.pack("<H", 1),
    "!region_edit_no_material": region_head(RO["Fill"], (0, 0, 0), (1, 1, 1)),
    "!region_edit_replace_one_state": region_head(RO["Replace"], (0, 0, 0), (1, 1, 1))
    + struct.pack("<H", 1),
    "!region_edit_paste_truncated": REGION_PASTE[:-1],
    "!region_edit_paste_short": region_head(RO["Paste"], (0, 0, 0), (2, 1, 1)) + region_cells([1]),
    "!region_edit_paste_long": region_head(RO["Paste"], (0, 0, 0), (1, 1, 1)) + region_cells([1, 2]),
    "!region_edit_trailing": region_head(RO["Fill"], (0, 0, 0), (1, 1, 1)) + struct.pack("<HB", 1, 0),
    "!voxel_mod_bad_reason": voxel_modification(0, 1, [((0, 0, 0), 1, [(0, 1)])]),
    "!voxel_mod_no_chunks": voxel_modification(VR["Edit"], 1, []),
    "!voxel_mod_no_changes": voxel_modification(VR["Edit"], 1, [((0, 0, 0), 1, [])]),
    "!voxel_mod_bad_index": voxel_modification(VR["Edit"], 1, [((0, 0, 0), 1, [(32768, 1)])]),
    "!voxel_mod_truncated": VOXEL_MOD[:-1],
    "!lod_index_bad_flags": lod_index(2, []),
    "!lod_index_truncated": lod_index(1, [(1, 2, 3, 4)])[:-1],
    "!lod_update_empty": lod_update([]),
    "!springs_negative_rate": springs([(0, (1.0, 2.0, 3.0), -1.0)]),
    "!springs_spring_nan": springs([(0, (1.0, 2.0, 3.0), float("nan"))]),
    "!spring_adjust_up_2": spring_adjust(0, 2),
    "!lod_fine_empty": lod_fine([]),
    "!lod_fine_index_level": lod_fine([(8, (64, 64, 64), 1)]),
    "!lod_request_empty": lod_request([]),
    "!lod_request_too_many": lod_request([(1, (0, 0, 0), 0)] * (c["lod"]["maxRequestSections"] + 1)),
    "!lod_request_level_zero": lod_request([(0, (0, 0, 0), 0)]),
    "!lod_request_level_too_high": lod_request([(c["lod"]["maxLevel"] + 1, (0, 0, 0), 0)]),
    "!lod_data_bad_form": lod_head(3, 1, (0, 0, 0), 0),
    "!lod_data_bad_level": lod_head(LF["Generated"], c["lod"]["maxLevel"] + 1, (0, 0, 0), 0),
    "!lod_data_unchanged_payload": lod_head(LF["Unchanged"], 1, (0, 0, 0), 1) + b"\x00",
    "!lod_data_truncated": LOD_EXPLICIT[:-1],
    "!resync_empty": struct.pack("<BH", T["ChunkResync"], 0),
    "!chunk_request_empty": struct.pack("<BH", T["ChunkRequest"], 0),
    "!resync_too_many": struct.pack("<BH", T["ChunkResync"], c["limits"]["maxResyncChunks"] + 1)
    + struct.pack("<iii", 0, 0, 0) * (c["limits"]["maxResyncChunks"] + 1),
    "!water_currents_bad_face": struct.pack("<BBii", T["WaterCurrents"], 2, 0, 0) + bytes(512),
    "!water_currents_truncated": struct.pack("<BBii", T["WaterCurrents"], 0, 0, 0) + bytes(511),
    "!capabilities_twice": struct.pack("<B", T["Capabilities"]) + capabilities(["a.b", "a.b"]),
    "!capabilities_bad_name": struct.pack("<B", T["Capabilities"]) + capabilities(["Upper"]),
    "!capabilities_truncated": vectors["capabilities"][:-1],
    "!capabilities_trailing": vectors["capabilities"] + b"\x00",
    "!markers_bad_version": struct.pack("<BBH", T["Markers"], 2, 0),
    "!markers_truncated": MARKERS[:-1],
    "!markers_id_twice": struct.pack("<BBH", T["Markers"], 1, 2)
    + marker(1, "home", (0, 0, 0), "", 0, (0.0, 0.0, 0.0), "") * 2,
    "!markers_bad_face": struct.pack("<BBH", T["Markers"], 1, 1)
    + marker(1, "home", (0, 0, 0), "", 2, (0.0, 0.0, 0.0), ""),
    "!theater_viewpoint_bad_flag": struct.pack("<BB", T["TheaterViewpoint"], 2),
    "!theater_viewpoint_truncated": vectors["theater_viewpoint"][:-1],
    "!theater_viewpoint_not_finite": struct.pack("<BBddd", T["TheaterViewpoint"], 1, float("nan"), 0.0, 0.0),
    "!world_settings_truncated": world_settings([(0x01, f32s(800.0, 400.0, 7.0))])[:-1],
    "!world_settings_tag_twice": world_settings([(0x81, f32s(1.0)), (0x81, f32s(2.0))]),
    "!block_registry_zero_parts": block_registry(0, 0, b""),
    "!block_registry_part_past_end": block_registry(2, 2, b"\x00"),
    "!block_registry_truncated": block_registry(0, 1, REGISTRY_PAYLOAD)[:-1],
    "!block_registry_too_long": struct.pack("<BHHI", T["BlockRegistry"], 0, 1, 256 * 1024 + 1),
    "!chunk_request_too_many": struct.pack("<BH", T["ChunkRequest"], c["limits"]["maxResyncChunks"] + 1)
    + struct.pack("<iii", 0, 0, 0) * (c["limits"]["maxResyncChunks"] + 1),
}

lines = ["# Generated by shared/protocol/make_vectors.py. Do not edit."]
lines += [f"{k} {v.hex()}" for k, v in {**vectors, **malformed}.items()]
(here / "vectors.txt").write_text("\n".join(lines) + "\n")
