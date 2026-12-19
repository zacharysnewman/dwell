# dwell-server

The dedicated server binary `dwell-server`: launch options, the world file's settings and permissions, the version lock on worlds, master heartbeats, the invite link and the fixed-step loop around `dwell-sim`.

**Not its job:** No game logic: that is `dwell-sim`; networking is `dwell-net`.

## Rules that always hold

- Host logic lives in `lib.rs` so it is tested; `main.rs` is wiring.
- A world opens only on its compatibility line ([`RELEASES.md`](../../docs/RELEASES.md) §6).

## Threads and ticks

The main thread runs the fixed-step loop (and the dev control's commands between ticks); `dwell-net`, the save
thread and, with `--dev-control`, the console's listener run beside it.

## Where to start

- `main.rs`: the binary
- `lib.rs`: options, world settings, version lock, heartbeat
- `dev.rs`: the dev control (`--dev-control PORT`, 127.0.0.1 only): commands and the log ring
- `tests/host.rs`: runs the binary

## Connections

- Depends on: [`dwell-look`](../dwell-look/), [`dwell-net`](../dwell-net/), [`dwell-protocol`](../dwell-protocol/), [`dwell-sim`](../dwell-sim/), [`dwell-storage`](../dwell-storage/), [`dwell-world`](../dwell-world/), [`dwell-worldgen`](../dwell-worldgen/)
- Used by: no Dwell crate (a binary or the WASM entry)
- Docs: [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) §10.1 Dedicated servers
- Check locally: `npm run check:sim` (in `client/`)

<!-- Keep this short (docs/DOCS.md): responsibility, rules, threads, entry points. The "Connections" lists are checked by tools/docs/docs.test.mjs against Cargo.toml. -->
