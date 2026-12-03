# dwell-characters

Characters as rigid chunky parts on a data rig: the generated rigs, looks, items and clips, their meshes, clip sampling and layering, clip selection from the controller's state, and your own body in first person.

**Not its job:** No skinned models (`dwell-models`), no GPU.

## Rules that always hold

- Characters, looks, items and clip roles by string (`"player"`, `"walk"`), never by index.
- Tables come from `shared/characters/gen.mjs`, the same data the Character Lab draws.

## Threads and ticks

None; called on the page's frame.

## Where to start

- `mesh.rs`: parts on bones
- `anim.rs`, `animator.rs`
- `own.rs`: first-person body

## Connections

- Depends on: [`dwell-protocol`](../dwell-protocol/)
- Used by: [`dwell-client`](../dwell-client/), [`dwell-models`](../dwell-models/)
- Docs: [CHARACTERS.md](../../docs/CHARACTERS.md) the design; [0041-characters.md](../../docs/adr/0041-characters.md) ADR 0041
- Check locally: `npm run check:render` (in `client/`)

<!-- Keep this short (docs/DOCS.md): responsibility, rules, threads, entry points. The "Connections" lists are checked by tools/docs/docs.test.mjs against Cargo.toml. -->
