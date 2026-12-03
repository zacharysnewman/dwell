# dwell-physics

Physics: Rapier (`rapier3d-f64`, enhanced determinism) behind Dwell's types, the voxel terrain collider and probes, and the player controller with its wire conversions and the client's predictor.

**Not its job:** No world simulation loop or bodies' game rules (`dwell-sim`), no rendering.

## Rules that always hold

- The same controller runs on the server and in the client's prediction; their ticks must agree.
- Face-local through `FaceFrame`; controller changes also pass the mirror suite (`DWELL_FACE=b cargo nextest run -p dwell-physics`).
- The controller's golden trace (`tests/golden/`) pins its behaviour.

## Threads and ticks

Called on the server's tick and the client's prediction tick; no threads of its own.

## Where to start

- `Physics`, `BodyHandle` (`physics.rs`)
- `controller.rs`: the player controller
- `predictor.rs`: the client's prediction and reconciliation
- `terrain.rs`: the voxel collider
- `net.rs`: wire conversions (`face_of_flags`, `face_bit`)

## Connections

- Depends on: [`dwell-blocks`](../dwell-blocks/), [`dwell-protocol`](../dwell-protocol/), [`dwell-world`](../dwell-world/)
- Used by: [`dwell-client`](../dwell-client/), [`dwell-game`](../dwell-game/), [`dwell-native`](../dwell-native/), [`dwell-sim`](../dwell-sim/)
- Docs: [PLAYER_CONTROLLER.md](../../docs/PLAYER_CONTROLLER.md) the controller spec; [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) §7 Physics, §9 Players
- Check locally: `npm run check:sim` (in `client/`)

<!-- Keep this short (docs/DOCS.md): responsibility, rules, threads, entry points. The "Connections" lists are checked by tools/docs/docs.test.mjs against Cargo.toml. -->
