# What moves a racer's car on the host between two movement samples

Evidence for the open point of the draft file `specs/police/pursuit-offences.feature` "which of the
racer's reported positions and speeds the host holds on each update", and for the research pursuit
specification section 11.65 (items 5 and 7: the opening walk of `won-outlaw-02-stage`, ours 436739,
recorded 436733..436736). No scenario text is proposed and nothing in a `.feature` file was edited.
The server is unchanged by this proposal.

Labels: TRACED (address read in the flat client image, base 0x140000000), OBSERVED (capture and
row), READ (file:line), RAN (script and output), INFERRED, CONSTRUCTED. The listings are in the
private workspace under `cache/scratch/post-prologue/lane-owalk/trace/` (`trace-receipt.txt`,
`placement-receipt.txt`, `srvphys-ctor-1441c72e0.txt`, `creator-143accb40.txt`) and the table of
section 4 under `lane-owalk/capture/` (`of_table.py`, `of_table.tsv`).

## 1. Result

The question asked was: does the vehicle entity's transform advance between movement samples on the
host, and does the road query read it one walk behind the sample?

- The route by which a physics step writes a body's pose back into its component is switched off for
  the host's race vehicle (TRACED, section 2). A physics step therefore cannot move the racer's car
  entity between two samples through the body listener.
- One writer of the entity's root transform slot (the slot the road query reads) was found: the
  vehicle entity's virtual slot 26 hands the first body's transform (that body virtual `+0x168`
  returns the pose is INFERRED) to the generic setter, which copies it into the root slot only when
  bit 22 of the entity's `+0x18` is clear (TRACED, section 2 item 7; whether that bit is clear for
  this entity was NOT read). What calls that slot, and when, was NOT found, nor whether the body moves in a physics
  step. So the question is narrowed, not settled: "the transform advances between samples"
  (explanation B of the round-19 plan) is excluded for the listener route, still possible through
  that pull, and the lag of the read (zero or one walk) is still open.
- So no change of the server's pose rule (`Players::keyframed_pose_at`,
  `crates/world/src/replication/players/vehicles.rs`, read by `scoring::walk_road`) is grounded by
  this trace, and none was made.

## 2. The body listener of the host's race vehicle does nothing (TRACED)

1. The race vehicle component's init (`ServerRaceVehicleComponent`, vtable `0x142198508`, slot 38
   `0x1441c96a0`) calls the physics factory `0x1441c90f0` at `0x1441c9729`. The factory allocates
   (`0x1437a4b20`, `0x1441c9289`), runs the base constructor `0x1441c72e0` (`0x1441c92b5`) and then
   installs the vtables of `ServerRaceVehiclePhysicsComponent` (class info `0x143026a90`, getter
   `0x1441c8ce0`): primary `0x142198bd0` at `+0x00` and `0x142198e58` at `+0x20`
   (`0x1441c92ba..0x1441c92cb`). The class's own constructor `0x1441c7f40` installs the same pair
   (`0x1441c7f4a..0x1441c7f60`).
2. The base constructor `0x1441c72e0` is `PartPhysicsComponent`'s (primary vtable `0x142198948`,
   getter `0x143ae5320`, class info `0x142fdb2d0`). It sets `rdi = this + 0x20` (`0x1441c732d`) and
   builds each body's descriptor with that pointer as the body's listener: `[desc + 0xc8] = rdi`
   (`0x1441c7462`, creator `0x143acc990`) or `[desc + 0x100] = rdi` (`0x1441c7569`, creator
   `0x143accc30`). The creators register it: `0x143accb40`, called first by `0x143accc30`
   (`0x143accc3f`), passes `[desc + 0x100]` to the registration `0x143adb960` at `0x143accbf8`; `0x143acc990`
   hands its descriptor (`r8`) to `0x143acc520` (`0x143acc9a2`), which passes `[desc + 0xc8]` to it
   at `0x143acc901`. `0x143adb960` stores the listener in the vector at `[rcx + 0xf8] + (byte 2 of the
   handle) * 32`, at the handle's word (`0x143adb974..0x143adb9f3`); that it is the table the readers
   of item 4 find at `[[world + 8] + 0xf8]` is INFERRED (same shape, not followed at run time).
   The constructor then sets every new body to the entity's root slot transform
   (`0x1441c75b0..0x1441c75fa`, `0x143adc1b0`).
3. The listener is called through its vtable at call time, so after construction it dispatches
   through `0x142198e58`. Its slots 0 and 1 are both `0x143293240`, which is `ret 0`.
4. Slot 0 is what the sync loop `0x143ad6f90` calls for each moving body after a physics step
   (`0x143ad70b2..0x143ad7105`, the table at `[[world + 8] + 0xf8]`). Slot 1 is what `0x143ad6b30`
   calls straight after a direct body set (`0x143ad6bd6..0x143ad6c30`), the path the movement-sample
   unpack takes (`0x1441ca531` -> `0x1441cace0` -> `0x143ae9e90` -> `0x143adc1b0`).
5. The base class's own listener vtable is `0x14208f6a8`: slot 0 is `0x143ae84a0`, which first syncs
   the component's other bodies (`0x143ae8760`) and then computes a matrix from the body's pose and the
   parent's transform and writes it as the component's local transform (`0x143ae86c9..0x143ae86fa`,
   `0x1437a8530`); slot 1 is `ret 0`. `ServerRaceVehiclePhysicsComponent` replaces that table with
   the all-`ret` one. So the host's race vehicle is the case where a simulated body is NOT copied back
   into its component, and the only pose it receives from the network goes to the bodies.
6. The vehicle entity (`ServerRaceVehicleEntity`, class info `0x143023030`, whose getter sits in
   slot 0 of the vtable `0x14218d068`) answers the component-transform notification of `0x1437a8530` with slot 29
   (`+0xe8`) `0x1437a6470` and slot 30 (`+0xf0`) `ret 0` (`0x1437a85b1..0x1437a85f4`). The unpack's own
   call writes an identity local transform for the vehicle component (`0x1441cace0` -> `0x1437a8530`)
   and does not write the root slot.
7. The root slot is written by the generic setter `0x143920200`. It first tests bit 22 of the
   entity's `+0x18` (`0x143920204..0x143920216`); when that bit is set it copies nothing and
   tail-calls `+0xf0` (`0x143920218..0x143920222`), which is `ret 0` for this entity. Whether bit 22 is
   set for the host's race vehicle was NOT read, so the write below is conditional. When the bit is
   clear it copies the 64-byte matrix to `T + 0x10 + 32 * (byte [T + 9] + 2 * byte [T + 0xa])` of
   `T = [entity + 0x38]` (`0x143920228..0x143920263`) and, when bit 3 is set, notifies through `+0xe0`
   (`0x143920269..0x143920292`). The road query's reader indexes the same way
   (`T + 0x10 + 32 * byte [T + 9] + 64 * byte [T + 0xa]`, `0x1446a0bc8..0x1446a0be5`). What
   `byte [T + 9]` holds, and whether it changes between a write and the pass-1 read, was NOT read;
   it bears on the read lag as much as `byte [T + 0xa]` does. `0x143917fc0` jumps to the setter with
   `r8 = 0`. The vehicle entity's slot 26
   (`+0xd0`, `0x144168ef0`, pointer at `0x14218d138`) asks the component at `[entity + 0x60]` for its
   transform through `+0x118` and calls `0x143917fc0` with it (`0x144168ef8..0x144168f12`). For
   `ServerRaceVehiclePhysicsComponent` `+0x118` is slot 35, `0x143ae4b30`, which looks up the
   component's first body (`[this + 0x30]` handle 0, `0x143ad1420`, `0x143ad13c0`) and calls its
   virtual `+0x168` with the output buffer (`0x143ae4b3a..0x143ae4b7c`). That `+0x168` returns the
   body's pose is INFERRED from its use in the sync loop (`0x143ad70bd` feeds its output to the
   listener at `0x143ad7105`); the body class was not identified, so it was not traced on that class.
   That `[entity + 0x60]` is this component is INFERRED: slot 28
   (`0x14416a390`) calls the component setter `0x143ae9e90` on the same field. So the root follows
   the chassis body whenever slot 26 runs and bit 22 is clear. Its callers were not found: the `+0xd0` calls read in the
   physics component manager (`0x143ae8922`, `0x143ae9515`, `0x143ae6bda`) and the entity core
   (`0x14391e4fb`) are made on components, not on the entity.

## 3. Not traced, and why each still matters

- **When the root is pulled.** The road query reads rows 0, 2 and 3 of slot
  `byte [T + 9] + 2 * byte [T + 0xa]` (in 32-byte units) of `T = [entity + 0x38]`
  (`0x1446a0bc8..0x1446a0c28`). The writer scan (`rootwrite_scan.py`, output `rootwrite_scan.txt`)
  lists seven sites: `0x1436e70f8`, `0x1437a8681`, `0x1437f7906`, `0x1438ff56e`, `0x14390fb7f`,
  `0x143920236` and `0x143aeab6e`. Read: `0x143920236` (in the setter `0x143920200`, item 7),
  `0x14390fb7f` (a store at `0x14390fb79..0x14390fbb5`, its function not identified),
  `0x143aeab6e` (in `0x143aeaac0`, reached only from `PhysicsProxyEntity`'s slot 25 `0x143aea350`)
  and, by the round-26 review, `0x1437a8681` (in the component setter `0x1437a8630`, which reads the
  root byte and does not write the root slot). Not read: `0x1436e70f8`, `0x1437f7906` and
  `0x1438ff56e`. Who calls the vehicle entity's slot 26 was not found. If it runs
  every tick after the physics step and the chassis body moves in that step, the transform advances
  between samples; if it runs only when a sample sets the bodies, it is held, and its place against
  pass 1 gives the lag.
- **What the body command does.** Taking a car queues body command `0x203` and leaving it `0x302`
  (`0x1441c9d65`, `0x1441c9e1d` through `0x143adaaa0`). The reader is `0x143ad72f0`, the first call of
  the sync loop (`0x143ad6fbe`): the command's low byte sets bit 2 or 3 of the body's pending word
  (`0x143ad73b9..0x143ad7402`); bit 2 (`0x302`) calls body virtual `+0x220` with 1, bit 3 (`0x203`)
  with 0 (`0x143ad778c..0x143ad7814`). What `+0x220` and the loop's skip test `+0x200` mean was not
  read: the body class was not identified.
- **Where the sync sits.** `0x143af10e0`, which the simulation tick calls at `0x14391ddcb` between
  pass 0 and pass 1, calls virtual `+0x10` on each element of the list at `[[sim + 0x68] + 8]`
  (`0x143af1107..0x143af1128`); `0x143adc230`, slot 2 of vtable `0x14208afa0`, holds both calls of the
  sync loop (`0x143adc7b1`, `0x143adc977`). That the list's elements carry that vtable is INFERRED
  (not read at run time). With slot 0 a no-op for this class it no longer decides the walk.

## 4. The fifteen ordinary openings: O - F (OBSERVED bounds; RAN `of_table.py`)

F is the walk of the host frame that first carries the racer's plb, P the walk of the frame that
first carries the pursuit's PursuitInfo, and the opening walk O lies in (previous frame, P]. Walks are
the frames' section walks (`lane-police/round16/*-transport-clocks.tsv`; Manu extracted the same way,
`manu_clock.py`); openings from `lane-open2/trace/delays.txt`.

| Recording | Sighting (s) | plb | F | P | O - F |
| --- | --- | --- | --- | --- | --- |
| outlaw drag | 789.095 | 2089 | 368604 | 368613 | 7..9 |
| Manu | 977.678 | 4918 | 454709 | 454724 | 13..15 |
| E1026 | 175.580 | 983 | 38814 | no PursuitInfo while the plb lives | - |
| outlaw drag | 823.272 | 2373 | 369630 | 369639 | 7..9 |
| Manu | 315.980 | 1893 | 434858 | 434867 | 7..9 |
| MRO | 535.520 | 2512 | 378947 | 378953 | 4..6 |
| MRO | 2977.553 | 7103 | 452207 | 452213 | 4..6 |
| Manu | 229.650 | 1219 | 432269 | 432275 | 4..6 |
| Manu | 771.944 | 3732 | 448538 | 448544 | 4..6 |
| Manu | 266.941 | 1453 | 433388 | 433394 | 4..6 |
| Manu | 1144.942 | 5808 | 459728 | 459734 | 4..6 |
| E1026 | 580.044 | 3057 | 50949 | 50955 | 4..6 |
| MRO | 3019.124 | 7309 | 453455 | 453461 | 4..6 |
| MRO | 2940.820 | 6891 | 451106 | no PursuitInfo while the plb lives | - |
| MRO | 578.826 | 2921 | 380249 | 380261 | 10..12 |

- Counted from `of_table.tsv` (its rows marked 'not ordinary (excluded)' left out): eight ordinary
  openings give 4..6, three 7..9, one 10..12 and one 13..15, and two have no PursuitInfo while the
  plb lives; 8 + 3 + 1 + 1 + 2 = 15.
- The round-19 plan's test needs O exactly: creation-walk-first gives O - F in 5..7, next-walk-first
  6..8. Of the fifteen bounds, 11 admit both hypotheses (the eight 4..6 contain 5 and 6, the three
  7..9 contain 7), 2 admit neither (MRO 578.826 s, plb 2921, 10..12; Manu 977.678 s, plb 4918,
  13..15) and 2 have no PursuitInfo. The table does not decide between the two hypotheses, and it
  does not yet hold the plan's condition (only openings where the racer was on the road and
  speeding steadily before the sighting): the opening offence of each was not checked.
- **Open difference.** The two openings MRO 578.826 s and Manu 977.678 s contradict the model of a
  query started on zeros that opens after eight updates from its creation, under both hypotheses:
  their pursuits opened at least two and at least five walks later than either allows. Whether they
  are openings by another offence, a pursuit of another racer, or a query not started at the plb's
  creation was not read.
- **Participants not settled.** `of_table.py` prints the ChaseTargetGoal target of each PursuitInfo
  but does not check it. In 7 of the 15 ordinary rows the target is None (Manu 977.678, MRO 535.520,
  MRO 2977.553, Manu 229.650, E1026 580.044, E1026 175.580, MRO 2940.820), so nothing there shows
  that P is this racer's pursuit; P is the first PursuitInfo frame after the plb, not a pursuit
  proven to be the racer's.
- O exactly needs the age of the mode's first record, as section 11.65 item 6 used for MRO ep3
  (0.101292 s on walk 436739). The timelines used here do not carry it; the decoder that gave that
  value was not identified in this round.
- INFERRED, only if every ordinary opening is a steady Speeding opening on a query started on zeros:
  in the eight 4..6 openings next-walk-first allows only O - F = 6, so O on a frame walk and the plb on
  the first walk of its frame window in all eight, and creation-walk-first allows only 5 or 6. Both are
  unlikely by chance for a sighting arriving at a random phase, which would point at openings that do
  not wait eight updates from the creation. Not used for anything until the offences are checked.

## 5. What this means for won-outlaw-02-stage

- Through the server's real path a constructed sighting on walk 436728 or 436729 opens on 436738,
  not 436736 (round-19 plan section 2.3, INFERRED there and not rerun here); the recorded sighting
  alone opens on 436739.
- The official walk 436736 needs the root transform inside 10 m at pass 1 of walk 436729. The
  remaining explanations are: A (no read lag and sequence 1016 received on walk 436729), C (the query
  not started on zeros), D (the lane distance of revision 436700) and B through the pull of section 2 item 7 (traced as
  far as the body; its schedule and the body's motion are not). This round excludes only the listener
  part of B.
- So the row cannot meet the method decision through the pose rule as it is grounded today. A server
  change would rest on a rule no address shows.

## 6. Decision the remaining gap needs (for the owner)

`tools/conformance/test_story_cases.py` line 777 (research `5d30d5261`, unchanged at the lane's
head) pins won-outlaw-02-stage's INPUT-LIMITED rows to `["walk_order"]`, and lines 784-787 require
every other row of that case to name the road query's constructor `0x144699ab0` in its absent data
(line 786) and a `pursuit::tracker::tests::` test (line 787). Those are expected values; nothing
here changes them. To let the case pass without a traced rule, a decision would have to say one of:

1. An `opening_walk` row for won-outlaw-02-stage may be named INPUT-LIMITED (line 777), with absent
   data naming the sighting call no recording holds (the handler `0x14462c2e0`, Cops selector 4
   method 0; section 11.65 items 1 and 2) instead of `0x144699ab0` (lines 784-787), AND the fixture
   may supply the walk on which the host first read revision 436702 (436729, FITTED). The capture
   bounds when the host received or held revision 436702 to walk 436729 or 436730; a READ on walk
   436729 fits only a read with zero lag (explanation A). Under the server's one-walk pose lag a
   read on 436729 would need receipt on 436728, which the 75 ms acknowledgement floor excludes. The
   sighting alone gives 436738; or
2. the case stays failing until the caller of the vehicle entity's slot 26 and the chassis body's
   motion (section 3) are traced, and the Mac chain's
   step 4 stays blocked by it.

## Not built

No server or harness change. The fixture of the round-19 plan section 4(b) through the real path was
not written: under today's pose rule it would assert 436738 and fail the official interval.
