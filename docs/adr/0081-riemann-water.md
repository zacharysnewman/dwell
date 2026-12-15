# ADR 0081: the near water's law is a finite-volume Riemann solver

- **Status:** accepted (owner, 2026-12-13: "Adopt it"); the near water's default since 0.79.17; batched (eight faces at a
  time) and its momentum saved (a `MOM1` record after the far water's, no compatibility break) in 0.79.19.
- **Context:** the near water (ADR 0060, `docs/WATER_SURFACE_GRID.md`) runs the local-inertial law (Bates et al. 2010,
  de Almeida's θ), which leaves out the water's own momentum and caps every face's flow at critical. Fast water is held
  below its real speed, and near the cap the surface goes jagged (BUGS.md #259: the 64-block dam, thousands of columns
  jagged by 25 cm+ for minutes). The owner asked for the Riemann solver, then to optimise it before deciding
  (`docs/proposals/RIEMANN_WATER.md`: 482 → 8 jagged columns against tens of thousands; ~33 ns a column-step against
  the law's ~42 ns; ~1.4× the steps in a fast flood, as it lets water run at real speed).
- **Decision:** the near water's columns carry momentum (`hu`, `hv`) beside their depth; each face's discharge is the
  mass flux of an HLL Riemann solver over the two sides rebuilt to the face's higher bed (hydrostatic reconstruction,
  Audusse et al. 2004), its momentum flux applied to the columns; no critical cap; Manning friction semi-implicit; the
  step bound over both directions' signals (`u + v + 2c`). The face discharges stay the interface the rest of the near
  water reads (balance, the outflow limiter, sleep accounts, the far water's edges, currents), so those keep their
  rules. A `flow.json` setting chooses the law while it is built; the save gains the momentum (a new compatibility line).
- **Consequences:** floods and chutes run at real speed and stay smooth; a fast flood costs ~1.4× today's flow time
  until the law is batched; still water sleeps as before. The far water (32 m cells, slow) keeps the local-inertial law
  for now. Older worlds' water record is read without momentum (the water starts from rest).
- **Stages:** (1) the law behind the setting, scalar, tests on both laws; (2) batched eight faces at a time; (3) sleep,
  the far handover, currents and the rest layer checked on it; (4) the save with momentum, the setting's default switched,
  a new compatibility line, measured on both dams and in the browser.
