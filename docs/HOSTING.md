# Hosting: where everything lives, and the Cloudflare move

Owner, 2026-12-10: "Can you table all this in a persistent way. We should figure out the migration to cloudflare, but I
don't remember what we planned for that. ... I don't remember where builds are hosted, where CI work runs, where the code
lives, etc." This page is the one place that answers those: §1 what runs where today (keep it current: a change that
moves any row updates it), §2 the free tiers we rely on, §3 the Cloudflare move as planned, §4 the "real launcher" idea.

The plan as a page with diagrams (owner, 2026-12-10): https://claude.ai/artifact/7sEB86XZBeJ4DPcnEiMpYQ (keep it in step
with §3).

## 1. Where everything lives today

Checked 2026-12-10.

| What                                                                | Where                                                                                                   | How it gets there                                                                                                                 | Cost                                                | Details                                                                                  |
| ------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| **Source code**                                                     | GitHub, `zacharysnewman/dwell`, **public**                                                              | pushes and PRs to `main`                                                                                                          | free                                                |                                                                                          |
| **CI** (checks on every PR and push)                                | GitHub Actions, GitHub-hosted `ubuntu-24.04` runners                                                    | `.github/workflows/ci.yml` (Rust, wasm, client, master, e2e shards), `docs.yml`                                                   | free (unlimited minutes because the repo is public) | about 100 runs a week                                                                    |
| **Releases** (one per merged PR)                                    | **GitHub Releases** on the repo: a `dwell-<version>.tar.gz` build per tag, plus dev pre-releases        | `.github/workflows/release.yml` assigns the version from the pending note, tags, uploads                                          | free                                                | [RELEASES.md](RELEASES.md), ADR 0014                                                     |
| **The website** `dropkickarcade.com/dwell/`                         | **GitHub Pages**, assembled from the releases                                                           | `.github/workflows/pages.yml` downloads the kept releases, unpacks each to `/dwell/v/<version>/`, writes `versions.json`, deploys | free                                                | 1 GB site cap, so old builds are retired (`shared/version/site-retention.json`; bug 180) |
| **The launcher** (version picker at `/dwell/`)                      | the same Pages site, same origin as every build                                                         | built from `client/launcher`, deployed with the site                                                                              | free                                                | picks the build a world or server needs; same origin so worlds and settings are shared   |
| **Domain and DNS** `dropkickarcade.com`                             | **Cloudflare** (nameservers `*.ns.cloudflare.com`), **proxied** (orange cloud) in front of GitHub Pages | Cloudflare dashboard                                                                                                              | free                                                | already done: this was an owner step of the move                                         |
| **Master server** (server list, join codes, friend-world signaling) | **Cloudflare Workers + Durable Objects**, `dwell-master.dropkick.workers.dev`                           | `.github/workflows/master.yml` (`wrangler deploy` on pushes to `main`)                                                            | free (Workers Free plan, no payment method)         | ADR 0013, `services/master/`                                                             |
| **TURN relay** (friend worlds on mobile data)                       | Cloudflare Realtime TURN, **not set up yet**: STUN only                                                 | a TURN key as Worker secrets (owner step, IMPLEMENTATION_PLAN Phase 5)                                                            | free tier                                           |                                                                                          |
| **Secrets**                                                         | GitHub repo secrets `CLOUDFLARE_API_TOKEN`, `CLOUDFLARE_ACCOUNT_ID`; variable `VITE_MASTER_URL`         | owner, in GitHub settings                                                                                                         |                                                     | the token is scoped for Workers only so far                                              |
| **Desktop app**                                                     | Electron, built locally (`npm run build-app` in `platforms/electron`)                                   | by hand after a merge                                                                                                             | free                                                | Capacitor (mobile) is planned, `platforms/capacitor`                                     |
| **Agent work**                                                      | this Mac (M1 Air), one heavy job at a time                                                              |                                                                                                                                   |                                                     | no cloud sessions (owner, 2026-11-15)                                                    |

## 2. The free tiers we rely on

From Cloudflare's docs, checked 2026-12-10. Over-limit requests fail rather than bill while the account has no payment
method (ADR 0013).

| Service                                                                                | Free allowance                                                                      | What it means for Dwell                                                                                                                                                             |
| -------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [Workers](https://developers.cloudflare.com/workers/platform/pricing/)                 | 100,000 requests a day (resets midnight UTC), 10 ms CPU a request                   | the master uses a small share. A Worker serving the game's files would count every file request: a game load is tens of files, so roughly a few thousand loads a day before the cap |
| [Durable Objects](https://developers.cloudflare.com/durable-objects/platform/pricing/) | SQLite-backed objects on the Free plan                                              | the master's `Directory` and `Room`                                                                                                                                                 |
| [Pages](https://developers.cloudflare.com/pages/platform/limits/)                      | **20,000 files per site**, 25 MiB per file, 500 builds a month; no bandwidth charge | a build is about 200 files, so **about 90 builds** fit: not "every version forever"                                                                                                 |
| [R2](https://developers.cloudflare.com/r2/pricing/) (object storage)                   | 10 GB stored, 1 M writes and 10 M reads a month, **no egress fees**                 | at about 8 MB a build, every release so far (500+) fits in 10 GB                                                                                                                    |
| [Realtime TURN](https://developers.cloudflare.com/realtime/turn/)                      | 1,000 GB a month (shared with the SFU); STUN free and unlimited                     | far more than friend worlds need                                                                                                                                                    |
| GitHub Actions, **public** repo                                                        | unlimited minutes                                                                   | what CI runs on today                                                                                                                                                               |
| GitHub Actions, **private** repo                                                       | 2,000 minutes a month (Free), 3,000 (Pro)                                           | far below what CI uses: the reason a private repo needs a self-hosted runner or a trimmed CI (§3)                                                                                   |
| GitHub Pages, **private** repo                                                         | needs a paid plan (Pro)                                                             | the reason the site moves off GitHub Pages before the repo goes private                                                                                                             |

## 3. The Cloudflare move (planned, not started)

**Why (owner, 2026-11-14):** "The main reason I'm considering moving mostly because I want my code no longer publicly
visible". Moving the site also ends the 1 GB cap and the stalled Pages deploys (owner, 2026-11-10: "Im thinking of
switching over to cloudflare. What would that look like?"; 2026-11-14: "I think we do want to make that migration to
cloudflare").

**What a private repo breaks today, and the fix for each:**

| Breaks when the repo goes private                                       | Fix                                                                                                  |
| ----------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| GitHub Pages (needs a paid plan for a private repo)                     | serve `/dwell/` from Cloudflare                                                                      |
| The launcher's old builds come from GitHub Releases, which turn private | keep every build on Cloudflare                                                                       |
| CI's free unlimited minutes (private: 2,000 a month; we use far more)   | a self-hosted runner on a machine the owner has, and/or heavy e2e suites nightly or before a release |
| What stays public anyway                                                | the built game (WASM and JavaScript), as for any web game; ship no source maps                       |

**The plan (2026-11-14), in order:**

1. **ADR** for the hosting move (supersedes the Pages part of ADR 0014).
2. **Builds on Cloudflare.** The release workflow uploads each new build once (a few MB, not the whole site).
   _Revised 2026-12-10:_ the 2026-11-14 plan said a Pages project, but Pages Free caps a site at 20,000 files (about 90
   builds), so **R2 with a small Worker** is the better fit (every build kept, no egress fees, no file cap). It was also
   the recommended host in the 2026-10-14 loader questions. The owner chooses (open decision 1).
3. **A test deploy** at a temporary address (`*.workers.dev` or `*.pages.dev`): the launcher, the version list, saved
   worlds, the music, the headers the game needs.
4. **A Worker route on `dropkickarcade.com/dwell/*`** that serves the game from Cloudflare. The URL stays exactly the
   same, so every player's saved worlds and settings (kept per site address) carry over. Rollback: remove the route
   (GitHub Pages keeps serving underneath until it is turned off).
5. **Switch over;** then turn off the GitHub Pages deploy for Dwell and the retention policy's trimming.
6. **CI for a private repo:** a self-hosted runner and/or trimming the heavy jobs.
7. **Flip the repo to private;** check releases, the master deploy and the site still work.

**The owner's steps:**

| Step                                                                                                                                                                     | Status                               |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------ |
| Cloudflare account on the Free plan, account ID and API token in the GitHub secrets                                                                                      | done (for the master, Phase 5)       |
| `dropkickarcade.com` DNS on Cloudflare and proxied                                                                                                                       | done (checked 2026-12-10)            |
| Widen the API token: **Account → Workers R2 Storage: Edit** (or **Cloudflare Pages: Edit**, per decision 1) and **Zone → Workers Routes: Edit** for `dropkickarcade.com` | not done (as of the last word on it) |
| Name a machine for the self-hosted CI runner                                                                                                                             | open                                 |
| Try the test address and say go                                                                                                                                          | after step 3                         |

**CI without a runner (owner, 2026-12-11: "I don't have a computer to use for self hosted CI").** Billed minutes,
2026-12-03 to 12-09 (60 runs): CI 52 a run (23 runs), Release 10 (13), Docs 1 (24): about 6,700 a month against a
private repo's 2,000.

| Option                                                                            | Fits free?                                | Notes                                                                                                                                                   |
| --------------------------------------------------------------------------------- | ----------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Cloudflare Workers Builds                                                         | no                                        | builds and deploys Workers only; Containers need the paid plan                                                                                          |
| CI in a public repo that holds only releases                                      | no                                        | checks need the source in the repo that runs them; a public releases repo can host builds (Releases and Pages stay free there) but cannot test the code |
| Release and Docs on every merge, the full CI on demand and before a minor         | yes (about 800 + a few full runs a month) | local checks before merge are already the rule (Merge before CI)                                                                                        |
| A quick per-PR CI (every job but the e2e browser suite) and the full CI on demand | yes, measured: about 1,450 a month        | below                                                                                                                                                   |

**The quick CI, measured** (owner, 2026-12-11: "Measure the quick version"; the same 23 CI runs, billed minutes a job): Rust
workspace 3.6, client test and build 3.5, client format/lint/typecheck 3.5, master 1.8, protocol 1.0, the summary job 1.0:
**14.4 a run**; the four e2e shards are 37.3 of the 52. CI runs on PRs (11) and again on pushes to `main` (12, merges and
release commits). A month (the week × 4.6): quick CI on PRs only ~730, Release ~600, Docs ~110: **~1,450 of 2,000**,
leaving ~550 (about ten full runs). Quick CI on pushes too would be ~2,230: over. A busy month (twice the merges) would
be over either way; over the limit, private runs stop until the month resets (no charge with a $0 spending limit).

**Open decisions:**

1. **Where builds live:** R2 + a Worker (recommended: every build, no file cap) or a Pages project (the 2026-11-14
   plan; about 90 builds on the Free plan).
2. **The CI machine:** which computer runs the self-hosted runner (this M1 Air would compete with local work; the M3
   Max, a spare PC, or a small cloud VM at roughly $5–20 a month), or trim CI instead, or both.
3. **The Worker request cap:** 100,000 requests a day covers testing and a small player base; past that, serve the
   files from R2's own public domain or a paid plan ($5 a month).

## 4. A "real launcher": the loader idea (dropped for Steam)

Owner, 2026-12-11: "I found out that Steam no longer allows app loaders. So our proposed pattern isn't going to work."
The loader below fetched game builds at run time; a Steam build cannot, so the idea is **dropped for Steam**. What still
stands: the web launcher at `/dwell/` (ADR 0014) and the Cloudflare move (§3), which serve the browser build only.

**Old worlds on Steam: beta branches** (owner, 2026-12-12). Steam ships one build, but worlds are locked to their
compatibility line ([RELEASES.md](RELEASES.md)). Each line gets a Steam beta branch (e.g. `0.49`) holding its last
build; the default branch is the newest line. A player opens an older world by picking its branch under the game's
Properties → Betas, and the game, finding a world from another line, names the branch it needs. Rejected: every line's
runtime in one build (the install grows each line) and worlds that upgrade forward (a converter per breaking change).
Planning only (owner, 2026-12-12: "This as planning only"): nothing is built for it yet.

The 2026-10-14 sketch, kept for the record: a **loader**
that owns the menus (main menu, world list, server browser, settings) and fetches each game build at run time,
instead of the version picker that hands over to a whole build directory. The drafted questions:
| Question                                 | Recommended option then                                                                                  |
| ---------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| What lives in the loader vs each release | the loader owns the menus; a release is only the game runtime                                            |
| Where the loader fetches builds          | **Cloudflare R2 + a Worker** (GitHub Release downloads send no CORS headers, so a page can't fetch them) |
| How a fetched build runs                 | a Service Worker cache on the same origin (shared worlds and device key; offline once cached)            |
| Electron and Capacitor                   | the same loader (iOS app review may restrict downloading code)                                           |

The Cloudflare move (§3, builds in R2) is what made this loader possible, which is likely the link remembered.
