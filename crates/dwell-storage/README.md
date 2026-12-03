# dwell-storage

World files: one `redb` database per world (a file natively, OPFS in the browser), chunk and LOD blobs as the protocol's palette + RLE compressed with LZ4, and the save thread.

**Not its job:** No decision about what to save or when (`dwell-sim` does that).

## Rules that always hold

- Chunks are stored with world state ids whose `block_states` table maps them to canonical strings, so a world outlives changes to runtime ids.
- The format is public API: a breaking change needs a new compatibility line.

## Threads and ticks

`WorldStore` writes on its own save thread natively; inline on the browser's tick, in steps (`SAVE_STEP_MS`).

## Where to start

- `db.rs`: tables
- `store.rs`: `WorldStore` and the save thread
- `codec.rs`: blob encoding
- `BytesFile`: a world file in memory

## Connections

- Depends on: [`dwell-blocks`](../dwell-blocks/), [`dwell-protocol`](../dwell-protocol/), [`dwell-world`](../dwell-world/)
- Used by: [`dwell-client`](../dwell-client/), [`dwell-native`](../dwell-native/), [`dwell-server`](../dwell-server/), [`dwell-sim`](../dwell-sim/)
- Docs: [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) §6.4 World Persistence; [0028-rust-port.md](../../docs/adr/0028-rust-port.md) ADR 0028 §8
- Check locally: `npm run check:sim` (in `client/`)

<!-- Keep this short (docs/DOCS.md): responsibility, rules, threads, entry points. The "Connections" lists are checked by tools/docs/docs.test.mjs against Cargo.toml. -->
