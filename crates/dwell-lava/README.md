# dwell-lava

Lava on its own surface grid: slow viscous flow, cooling into rock, quenching to obsidian with steam where water touches, vents as data, and burning.

**Not its job:** No look yet; the server (`dwell-sim` `lava.rs`) holds and ticks the fields.

## Rules that always hold

- Scheduled like water: near players every tick, fast-forwarded elsewhere (`Field::advance`).
- Tuning is data (`shared/fluids/lava.json`); fluids and vents by name.

## Threads and ticks

The server's tick.

## Where to start

- `field.rs`: `Field`
- `burn.rs`
- `save.rs`
- `data.rs`

## Connections

- Depends on: [`dwell-blocks`](../dwell-blocks/), [`dwell-world`](../dwell-world/)
- Used by: [`dwell-client`](../dwell-client/), [`dwell-mesh`](../dwell-mesh/), [`dwell-sim`](../dwell-sim/)
- Docs: [VOLCANOES.md](../../docs/proposals/VOLCANOES.md) §6; [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) §6.8 Lava
- Check locally: `npm run check:sim` (in `client/`)

<!-- Keep this short (docs/DOCS.md): responsibility, rules, threads, entry points. The "Connections" lists are checked by tools/docs/docs.test.mjs against Cargo.toml. -->
