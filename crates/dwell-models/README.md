# dwell-models

Skinned models: the model table generated from `shared/models`, a GLB reader (mesh, skin, clips), clip sampling and blending, skinning matrices, and the role → clip player.

**Not its job:** No rigid-part characters (`dwell-characters`), no GPU (`dwell-client`).

## Rules that always hold

- The model list is data (`shared/models/models.json`); models by name.
- The player's model is built in (`PLAYER_GLB`); others are data until they spawn.

## Threads and ticks

None; called on the page's frame.

## Where to start

- `glb.rs`: the reader
- `anim.rs`: sampling and blending
- `first_person.rs`, `grip.rs`
- `models.gen.rs`

## Connections

- Depends on: [`dwell-characters`](../dwell-characters/)
- Used by: [`dwell-client`](../dwell-client/), [`dwell-mesh`](../dwell-mesh/)
- Docs: [CHARACTERS.md](../../docs/CHARACTERS.md) §11; [0070-skinned-models.md](../../docs/adr/0070-skinned-models.md) ADR 0070
- Check locally: `npm run check:render` (in `client/`)

<!-- Keep this short (docs/DOCS.md): responsibility, rules, threads, entry points. The "Connections" lists are checked by tools/docs/docs.test.mjs against Cargo.toml. -->
