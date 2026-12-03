# How the docs work

What each kind of doc is for, where a new fact goes, and what CI checks. Keep docs about **why and
boundaries** — rules that always hold, ownership, threads and ticks, rejected alternatives — not every
field: the code has the fields.

## 1. Kinds of doc

| Kind | Where | Holds | Changes |
| --- | --- | --- | --- |
| Agent rules | [`CLAUDE.md`](../CLAUDE.md), [`AGENT_QUICKSTART.md`](AGENT_QUICKSTART.md) | How to work in the repo | When a rule changes |
| Project map | [`PROJECT_MAP.jsonl`](../PROJECT_MAP.jsonl) | One line per folder or file that matters: what it is, its doc | With every new or moved folder (CI checks it) |
| Architecture | [`ARCHITECTURE.md`](ARCHITECTURE.md) and sub-specs ([`PLAYER_CONTROLLER.md`](PLAYER_CONTROLLER.md), [`BIFACIAL_WORLD.md`](BIFACIAL_WORLD.md)) | What is built now and its rules (context, containers, every system). No history | In the change that alters the architecture |
| Components | `crates/*/README.md` | Each crate's job, rules, threads, entry points, connections | When its job or rules change (a test checks its connections) |
| Flows | [`FLOWS.md`](FLOWS.md) | Sequence diagrams of the main runtime paths | When a flow changes |
| Decisions | [`adr/`](adr/README.md) | One decision each: context, options, consequences. Immutable; superseded by a newer one | A new ADR per decision |
| Designs | `docs/<FEATURE>.md` from [`templates/DESIGN_DOC.md`](templates/DESIGN_DOC.md) | The owner's intent, then the data, engine, flow, budgets, tests | While the feature is built |
| Proposals | [`proposals/`](proposals/README.md) | Investigated, not adopted (an RFC) | Adopted: an ADR and a design doc; else deleted |
| Generated reference | [`BUDGETS.md`](BUDGETS.md), [`DATA_FILES.md`](DATA_FILES.md) | Budgets and data files, from their sources | Never by hand: regenerate |
| Vocabulary | [`GLOSSARY.md`](GLOSSARY.md) | Dwell's terms | When a term is coined or changes |
| Risks | [`RISKS.md`](RISKS.md) | Prototypes, debt, known CI failures | When debt is taken on or paid |
| Working logs | [`WORK_QUEUE.md`](WORK_QUEUE.md), [`BUGS.md`](BUGS.md), [`IMPLEMENTATION_PLAN.md`](IMPLEMENTATION_PLAN.md) | The owner's queue, open bugs, open phases | Every request, bug and phase step |
| Archive | [`archive/`](archive/README.md) | Finished items moved out of the working logs | When an item is done and confirmed |

## 2. Where does this fact go?

The rule that every change keeps these current, with the table of what changes with what, is CLAUDE.md
"Requirement: keep all documentation up to date".


- A rule that always holds for one crate → its README; across crates → `ARCHITECTURE.md`.
- Why we chose X over Y → an ADR. How it got this way → the ADR or the plan, not `ARCHITECTURE.md`.
- A number the game holds itself to (ms, cells a tick, bytes a frame) → `shared/budgets/budgets.json`.
- What the owner asked, in their words → `WORK_QUEUE.md` (CLAUDE.md "record the owner's requests").
- Something we know is wrong or temporary → `RISKS.md` (a bug the owner reported → `BUGS.md`).

## 3. What CI checks (`.github/workflows/docs.yml`)

Runs on every push and PR, docs-only ones included, in plain Node (no install). Locally: `npm run check:tools`
in `client/`, or the scripts one by one.

| Check | Script | Fails when |
| --- | --- | --- |
| Links | `node tools/docs/links.mjs` | A relative link in any tracked `.md` names a missing file or heading |
| Project map | `node tools/docs/projectmap.mjs` (`--missing` lists the gaps) | A required folder or file has no line, a line names a missing path, or the map is out of order |
| Budgets | `node shared/budgets/gen.mjs` | A budget's value disagrees with its source, or `BUDGETS.md` is stale |
| Data files | `node tools/docs/datafiles.mjs` | `DATA_FILES.md` is stale |
| Crate READMEs | `node --test tools/docs/docs.test.mjs` | A crate has no README, or its "Depends on" / "Used by" disagree with `Cargo.toml` |
| Architecture | `node tools/docs/archcheck.mjs <base> <head>` (PRs) | A path in `tools/docs/arch-paths.json` changed without `ARCHITECTURE.md`, an ADR or a sub-spec, and no line `Architecture: unchanged — <why>` in the PR body or a commit message |

The architecture check's paths are data (`tools/docs/arch-paths.json`): add a path when a new part of the
architecture appears, with why it counts.

## 4. The project map

`PROJECT_MAP.jsonl` at the root: one JSON object per line, `{"path", "what", "docs"?}`, sorted by path, a
folder's path ending in `/`. Find things by topic with grep (`grep -i water PROJECT_MAP.jsonl`) or `jq`. Its
coverage rules (which folders must be listed) are `COVERAGE` in `tools/docs/projectmap.mjs`; deeper paths
may be added freely. A new top-level folder, crate, `shared/` folder, doc or client module fails CI until it
has a line.
