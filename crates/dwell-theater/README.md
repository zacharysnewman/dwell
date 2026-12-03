# dwell-theater

Theater mode's camera engine: camera paths as data (keyframes, segments with a move kind and an easing), evaluation at a time into a pose, a frame-rate independent player with smoothed tracking, and presets.

**Not its job:** No UI (`client/src/theater`), no recording.

## Rules that always hold

- Paths and presets are data (`shared/theater/presets.json`), read with messages naming the bad entry.
- Both faces through `FaceFrame`.

## Threads and ticks

None; called on the page's frame.

## Where to start

- `path.rs`
- `eval.rs` → `Pose`
- `player.rs`
- `preset.rs`
- `viewpoint.rs`

## Connections

- Depends on: [`dwell-world`](../dwell-world/)
- Used by: [`dwell-client`](../dwell-client/)
- Docs: [THEATER_MODE.md](../../docs/THEATER_MODE.md) the design
- Check locally: `npm run check:ui` (in `client/`)

<!-- Keep this short (docs/DOCS.md): responsibility, rules, threads, entry points. The "Connections" lists are checked by tools/docs/docs.test.mjs against Cargo.toml. -->
