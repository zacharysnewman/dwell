# dwell-look

The look as data: palette, face tints, the day/night cycle, sky, fog, atmosphere, clouds, lights, water tiers, SSAO and the other effects' tunables, shared by the meshers and the renderer.

**Not its job:** No drawing: the renderer (`dwell-client`) and meshers read it.

## Rules that always hold

- Everything the meshers, lights and fog must agree on lives here, generated from `shared/look/*.json`.
- Colours are sRGB 0–1 unless a name says linear.

## Threads and ticks

None; data and pure functions.

## Where to start

- `daynight.rs`: the cycle
- `clouds.rs`, `fog.rs`, `atmosphere.rs`
- `lights.rs`
- `water_tiers.rs`, `ssao.rs`, …

## Connections

- Depends on: [`dwell-blocks`](../dwell-blocks/), [`dwell-protocol`](../dwell-protocol/), [`dwell-world`](../dwell-world/)
- Used by: [`dwell-client`](../dwell-client/), [`dwell-game`](../dwell-game/), [`dwell-mesh`](../dwell-mesh/), [`dwell-native`](../dwell-native/), [`dwell-server`](../dwell-server/), [`dwell-sim`](../dwell-sim/)
- Docs: [ART_DIRECTION.md](../../docs/ART_DIRECTION.md) art direction; [DAY_NIGHT.md](../../docs/DAY_NIGHT.md) day/night
- Check locally: `npm run check:render` (in `client/`)

<!-- Keep this short (docs/DOCS.md): responsibility, rules, threads, entry points. The "Connections" lists are checked by tools/docs/docs.test.mjs against Cargo.toml. -->
