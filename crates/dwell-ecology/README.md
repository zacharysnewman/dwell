# dwell-ecology

The far ecology: deer herds and wolf packs as data records on a coarse grid of a face's island, forage per cell, fast-forwarded over whole days.

**Not its job:** No individuals near players (`dwell-sim` `herds`), no rendering yet.

## Rules that always hold

- Face-local: one ecosystem per face, in face-local metres.
- Tuning is data (`shared/ecology/ecology.json`); species by name.
- No dependency on the server core; the server saves it with `Ecosystem::to_bytes`.

## Threads and ticks

Stepped by the server's tick by the world's days.

## Where to start

- `sim.rs`: `step`
- `island.rs`
- `data.rs`: `Data::find`
- `codec.rs`

## Connections

- Depends on: [`dwell-worldgen`](../dwell-worldgen/)
- Used by: [`dwell-sim`](../dwell-sim/)
- Docs: [ECOLOGY.md](../../docs/ECOLOGY.md) the design; [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) §5.4
- Check locally: `npm run check:sim` (in `client/`)

<!-- Keep this short (docs/DOCS.md): responsibility, rules, threads, entry points. The "Connections" lists are checked by tools/docs/docs.test.mjs against Cargo.toml. -->
