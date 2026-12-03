# Runtime flows

The main paths through the running game, drawn as sequence diagrams (the C4 model's dynamic view). Each
says what happens in order and who owns each step; the details are in the sections they link to. When a
flow changes, update its diagram in the same change ([`DOCS.md`](DOCS.md)); the architecture check counts
this file as an architecture doc.

Participants used throughout: **Shell** (the TypeScript page, `client/src`), **Client** (`dwell-client`
WASM: session, game loop, prediction, renderer), **Workers** (job workers: generation and meshing),
**Server** (`dwell-sim`, in `dwell-server` natively or in the local-mode worker), **Pool** (the server's
worldgen pool or server-jobs worker), **Store** (`dwell-storage`).

## 1. Joining a server

The handshake, registry sync, the verification chunk and the start of streaming
([ARCHITECTURE.md](ARCHITECTURE.md) §8.3, §6.3 "Authority, storage, and streaming", §10.4; ADR 0038).

```mermaid
sequenceDiagram
  participant Shell
  participant Client
  participant Workers
  participant Server
  Client->>Server: open WebTransport / WebRTC (loopback in local mode)
  Client->>Server: ClientHello (protocol version, device public key)
  Server->>Client: Challenge (nonce)
  Client->>Shell: sign the nonce (device key, WebCrypto)
  Shell-->>Client: signature
  Client->>Server: ClientAuth (signature)
  alt wrong version, banned, full
    Server->>Client: Reject (reason)
  else accepted
    Server->>Client: BlockRegistry parts (every state by name)
    Note over Client: maps the server's state ids to its own
    Server->>Client: Welcome (player id, seed, generator version, world settings, verification chunk)
    Client->>Workers: generate the verification chunk
    Workers-->>Client: voxels
    Client->>Server: WorldgenCheck (hash, or 0)
    Note over Server: match: generated mode; mismatch or 0: full-chunk mode
    Server->>Client: LodIndex (modified LOD sections), ChunkData around the player
    Client->>Workers: generate Generated chunks, mesh all
    Note over Client: terrainReady; prediction starts (flow 2)
  end
```

## 2. A tick: input, prediction, snapshots

The fixed 60 Hz loop on both sides; snapshots at 20 Hz ([ARCHITECTURE.md](ARCHITECTURE.md) §4.2, §9.3;
[`PLAYER_CONTROLLER.md`](PLAYER_CONTROLLER.md)).

```mermaid
sequenceDiagram
  participant Client
  participant Server
  loop every 16.7 ms on the client
    Client->>Client: sample input, predict one tick (same controller and Rapier setup)
    Client-)Server: PlayerInput (newest 4 frames, datagram)
  end
  loop every 16.7 ms on the server
    Server->>Server: drain and validate inputs by sequence
    Server->>Server: apply edits → integrity → awaken bodies (flow 4)
    Server->>Server: controllers, physics.step, sleep and re-bake
  end
  Server-)Client: PhysicsSnapshot every 3rd tick (players, bodies, acked input)
  Client->>Client: reconcile: rewind to the acked tick, replay newer inputs
  Client->>Client: remote players interpolated INTERP_DELAY_MS in the past
```

## 3. A block edit

The client predicts; the server decides ([ARCHITECTURE.md](ARCHITECTURE.md) §6.5, "edit prediction").

```mermaid
sequenceDiagram
  participant Client
  participant Server
  participant Others as Other clients
  Client->>Client: target a cell, show the edit at once (predicted)
  Client->>Server: BlockEditRequest (cell, state by id, sequence)
  Server->>Server: validate (reach, permissions, build volume, placement rules, mode)
  alt accepted
    Server->>Server: apply; chunk revision + 1; collision re-synced this tick
    Server->>Client: VoxelModification (changed cells)
    Server->>Others: VoxelModification (to each client streaming the chunk)
  else refused
    Note over Server: nothing changes
  end
  Server->>Client: EditAck (sequence)
  Note over Client: held server changes to those cells apply: prediction kept or rolled back
  Client->>Client: re-mesh the chunk in a worker; sounds from the old and new states
```

## 4. Pieces that lose their support (felling)

Built for felling; the general collapse pipeline is planned ([ARCHITECTURE.md](ARCHITECTURE.md) §7.1–7.3,
[`FELLING.md`](FELLING.md)).

```mermaid
sequenceDiagram
  participant Server
  participant Physics as dwell-physics (Rapier)
  participant Clients
  Server->>Server: an edit removes a cell
  Server->>Server: support search from the neighbours (block data: ground, carrier, rider, falls), budgeted
  alt every piece still supported
    Note over Server: done (flow 3)
  else a detached piece
    Server->>Server: remove its cells from the grid (same VoxelModification)
    Server->>Physics: one body: compound collider of merged boxes, mass from densities
    Server-)Clients: EntitySpawn, then the body in PhysicsSnapshot
    loop while moving
      Physics->>Server: step
      Server-)Clients: snapshots (interpolated on clients)
    end
    Physics->>Server: asleep (below the sleep threshold)
    Server->>Server: re-bake: write its cells back into the grid where it lies
    Server-)Clients: EntityDespawn + VoxelModification
  end
```

## 5. Saving and opening a world

The world file is one redb database; the browser's has no I/O thread
([ARCHITECTURE.md](ARCHITECTURE.md) §6.4; [`BUDGETS.md`](BUDGETS.md) "Save step").

```mermaid
sequenceDiagram
  participant Server
  participant Store as dwell-storage
  participant Disk as File / OPFS
  Note over Server,Disk: Opening
  Server->>Store: open (version lock: refuse another compatibility line)
  Store->>Disk: read meta, block_states, settings
  Store-->>Server: world time, seed, generator, settings, LOD cache (dirty rows recomputed)
  Note over Server,Disk: Autosave, when due
  Server->>Server: ask the water for its record a little ahead
  Server->>Store: modified chunks (world state ids → names), LOD sections, bodies, players, tables
  alt native
    Store->>Disk: commit on the save thread
    Store-->>Server: finished, collected at the next tick's start
  else browser (inline)
    loop each tick, at most the save step
      Server->>Store: encode the next part
    end
    Store->>Disk: commit (a tick of its own)
  end
```

## 6. Crossing to the other face

Face B is face A mirrored; a body changes face when it crosses the midplane
([ARCHITECTURE.md](ARCHITECTURE.md) §6.3 "Bifacial world", [`BIFACIAL_WORLD.md`](BIFACIAL_WORLD.md) §10–12).

```mermaid
sequenceDiagram
  participant Player
  participant Controller as Controller (server and prediction)
  participant Client
  Player->>Controller: climbs or drops into a portal, digs to the bedrock, or goes over the rim
  Controller->>Controller: within the flip band: no gravity hover, pulled across the midplane
  Controller->>Controller: past the midplane (5 cm hysteresis): face switches, state mirrored through FaceFrame
  Controller-->>Client: the face bit in snapshots and prediction
  Client->>Client: the body and view turn over (face_flip); gravity points to the new ground
  Note over Client: everything face-local reads the new face through FaceFrame
```

## 7. Defeat and the nearest shrine

Humans never die: they kneel, fade and stand up at the nearest resurrection shrine
([`SHRINES.md`](SHRINES.md) §5, [`CHARACTERS.md`](CHARACTERS.md) §11.13).

```mermaid
sequenceDiagram
  participant Server
  participant Client
  Server->>Server: health reaches 0: defeat (kneel, then fade; shared/defeat timings)
  Server-)Client: PlayerEvent (defeated)
  Server->>Server: respawn point: the shrine nearest where they fell, on that face (else the world spawn)
  Server-)Client: stream the shrine's ring ahead (respawn preload)
  Server->>Server: stand the player up at the shrine
  Server-)Client: snapshot at the new position; prediction resets there
```
