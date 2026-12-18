# Reservoirs

## How it works

A reservoir is a lake made (or enlarged) by a dam, to store water when it's plentiful and release it when it's needed:
supply, irrigation, power, navigation, flood control. Its storage is in layers:

- **Dead (inactive) storage:** below the lowest outlet; can't be drained by gravity; where sediment is allowed to
  collect, as long as it doesn't block the lowest outlet.
- **Active (conservation) storage:** between the lowest outlet and the normal full level; what is used.
- **Flood (surcharge) storage:** above the normal level, kept empty to absorb flood inflow; the excess goes over or
  through the **spillway**. The maximum water level is set by the design flood and the spillway's gate rule.

Operating rules decide releases by season and level (fill in the wet season, draw down in the dry, keep flood space
before the storm season). Downstream a dam evens out the river's flow, traps its sediment (the river below erodes
harder: "hungry water"), and changes its temperature.

## Numbers

- Sedimentation: average storage loss ~0.5–1 % of capacity a year (review); the Aswan High Dam lost 45 % in six years
  of siltation (case study). Sediment reduces storage at every level, raises upstream flooding and can block outlets
  and intakes (US Bureau of Reclamation).
- Evaporation: in a study of seven reservoirs it hurt performance more than sedimentation; planning includes it
  explicitly.
- *(textbook)* Large reservoirs in hot climates lose 1–3 m of water depth a year to evaporation.

## Connects to

Are [lakes](lakes.md) on [rivers](rivers.md) behind dams ([aqueducts and water works](aqueducts.md)); lose to
[evaporation](evaporation.md) and seepage into [groundwater](groundwater.md); fill with sediment
([erosion and deposition](erosion-and-deposition.md)); regulate a [watershed](watersheds.md)'s floods and droughts.

## In Dwell now

Players can dam rivers with blocks; the water backs up to the dam's crest and spills over it (the near grid and the far
water's measured sills, `FarGrid::set_measured`). No outlets, gates, sediment or evaporation, so a reservoir only fills
and spills.

## Game notes

A reservoir is a dam plus controllable outlets: a gate block (open/shut a face) at the dam's foot gives dead storage
(below it) and active storage (above), and a spillway is just a lower notch in the crest. Evaporation makes storage a
decision, not a free battery.

## Sources

- [US Bureau of Reclamation: reservoir sedimentation research](https://www.usbr.gov/research/projects/detail.cfm?id=2943)
- [India Central Water Commission: reservoir chapter (PDF)](https://cwc.gov.in/sites/default/files/nwauser/chap5.pdf)
- [Illinois State Water Survey CR-552 (PDF)](https://www.isws.illinois.edu/pubdoc/CR/ISWSCR-552.pdf)
- [Murat and Adeloye: evaporation and sedimentation effects on reservoir performance (PDF)](https://www.iitr.ac.in/rwc2020/pdf/papers/RWC_180_Murat_and_Adeloye.pdf)
- [DTIC: reservoir sedimentation (PDF)](https://apps.dtic.mil/sti/pdfs/ADA402440.pdf)
- [Aswan High Dam siltation case study (PDF)](https://jesaun.journals.ekb.eg/article_120433_f5f7934264a18bc242e9dc1836cfd3da.pdf)
