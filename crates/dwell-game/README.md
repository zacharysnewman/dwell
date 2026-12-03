# dwell-game

Platform-free client game logic: remote interpolation, eye smoothing, the camera across the faces, input (keyboard, mouse, touch, gamepad), flight, targeting and edit requests, build drag, chunk streaming, the streaming and upload budgets, HUD text and sounds' events.

**Not its job:** No rendering, WASM bindings or DOM (`dwell-client`, the shell).

## Rules that always hold

- Platform-free: time is passed in; the renderer, mesher, worldgen and network are traits or callbacks, so everything runs natively under test.
- Gamepad bindings and items are data (`shared/input`, `shared/items`).

## Threads and ticks

The page's main thread, inside the frame.

## Where to start

- `chunk_stream.rs`, `stream_budget.rs`, `upload_budget.rs`
- `input.rs`, `touch.rs`, `gamepad.rs`
- `block_interaction.rs`, `edit_prediction.rs`
- `remotes.rs`, `eye.rs`, `face_flip.rs`

## Connections

- Depends on: [`dwell-blocks`](../dwell-blocks/), [`dwell-look`](../dwell-look/), [`dwell-physics`](../dwell-physics/), [`dwell-protocol`](../dwell-protocol/), [`dwell-world`](../dwell-world/)
- Used by: [`dwell-client`](../dwell-client/), [`dwell-native`](../dwell-native/)
- Docs: [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) §5 Client; [GAMEPAD.md](../../docs/GAMEPAD.md) gamepad
- Check locally: `npm run check:ui`, `npm run check:audio` (in `client/`)

<!-- Keep this short (docs/DOCS.md): responsibility, rules, threads, entry points. The "Connections" lists are checked by tools/docs/docs.test.mjs against Cargo.toml. -->
