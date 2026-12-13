# dwell-sim

The authoritative server core: sessions and the handshake, the fixed tick, snapshots, terrain streaming, LOD propagation, edits, bodies and felling, water and lava, creatures and the ecology, blasts, hosting and persistence.

**Not its job:** No sockets, OS calls or threads it doesn't own: the host (`dwell-server` natively, `dwell-client`'s local mode in the browser) feeds it transport events.

## Rules that always hold

- The host calls `Server::step` at `SIM_HZ` and drains the outbox; the same core runs natively and in the browser.
- Server-authoritative: clients only request; every edit and move is validated here.
- Long work goes to pools (`worldgen_pool`, `jobs`, the water thread) within the tick budgets ([`BUDGETS.md`](../../docs/BUDGETS.md)).

## Threads and ticks

One tick thread; the worldgen pool and the water grid on their own threads natively (workers in the browser).

## Where to start

- `server.rs` / `server/`: `Server`, the tick and sessions
- `fixed_step.rs`, `clock.rs`
- `watergrid.rs`, `water/`: the water grid; `farwater.rs`: the far water (the whole disc on 32 m cells, springs,
  the ready fill)
- `felling.rs`, `blasts.rs`, `lava.rs`, `creatures.rs`, `herds.rs`
- `lod_propagation.rs`

## Connections

- Depends on: [`dwell-blocks`](../dwell-blocks/), [`dwell-ecology`](../dwell-ecology/), [`dwell-lava`](../dwell-lava/), [`dwell-look`](../dwell-look/), [`dwell-physics`](../dwell-physics/), [`dwell-protocol`](../dwell-protocol/), [`dwell-storage`](../dwell-storage/), [`dwell-world`](../dwell-world/), [`dwell-worldgen`](../dwell-worldgen/)
- Used by: [`dwell-client`](../dwell-client/), [`dwell-native`](../dwell-native/), [`dwell-server`](../dwell-server/)
- Docs: [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) §4 Server; [FLOWS.md](../../docs/FLOWS.md) runtime flows
- Check locally: `npm run check:sim` (in `client/`)

<!-- Keep this short (docs/DOCS.md): responsibility, rules, threads, entry points. The "Connections" lists are checked by tools/docs/docs.test.mjs against Cargo.toml. -->
