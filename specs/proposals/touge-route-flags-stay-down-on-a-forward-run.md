# A forward touge run never raises the route flags

Proposed for the owner's approval as one addition to the approved
`specs/events/touge.feature`. No approved or draft file is changed.

Reason: the touge score logic replicates two route flags to the driver (tougescorelogic
SyncedBool #3, drifting on the route, and #7, wrong way). The approved touge scenarios cover the
holding period and the placing, not these flags. Once the driver's road position reached its own
score logic (gymscore lane, dc85f07b), our host raised the wrong-way flag about 2 s after the
first road position and then toggled both flags while the driver drifted forward (15 state
updates in won-touge-014 at d84c91ca). The official host never updates either flag in a
finished forward run.

## Proposed scenario

    # Evidence [OBSERVED, READ, TRACED, RAN]:
    #   OBSERVED - official tougescorelogic ghosts (only the driver's is replicated): created with
    #   BoolProperty false/false and never updated in the finished forward runs mro-easy
    #   touge_014_nar runs 1, 3 and 6 (ghosts 680, 6259, 1050) and drift-prestige touge014pres
    #   run 2 (ghost 1559). Updates appear only in runs that went wrong (mro run 2 left the route,
    #   runs 4 and 5 did not finish; outlaw-short touge002). Counted with off_flags.py over the
    #   full ref-mro-3f39bf73 world.json (r37 gymscore lane review, 171,703 rows).
    #   READ - gameplay/scoring/driftscorerouteenforcinglogicprefab: CompareInt #14 compares the
    #   road position (interface, A) with ConditionalInt #17 (B; Condition true, ValueIfTrue
    #   2147483647, fed by PropertyGate #7); A<B starts Delay #19, sets Bool #10 and latches the
    #   position through gate #7; after 2 s CompareInt #15 (A>B) clears Bool #10 (wrong way) and
    #   relatches. CompareInt #13 (gate #7 vs ConditionalInt #18) drives Bool #9. tougescorelogic
    #   #7 = Not(Bool #10); #3 = drifting and not Bool #9 and Bool #10.
    #   TRACED (static, supported image 92aa6ff4 + runtime-rdata 21387557): ConditionalInt bind
    #   0x1444eef40 allocates Output as Int32 0; its activation 0x1444ef750 -> 0x1444f2370 reads
    #   Condition and the selected ValueIfTrue/ValueIfFalse and force-publishes it. The CompareInt
    #   and CompareFloat property callbacks 0x1437a7720 / 0x1437a74e0 return, without setting the
    #   pending flag and without reading, while a bound A or B has never been written (property
    #   flag bit 6, the bit the ordinary publication 0x1433ce4d0 reports as "first").
    #   RAN - the server test the_touge_route_flags_stay_down_on_a_forward_run (touge_014_nar,
    #   production touge_imports, falling remaining distance) passes. The story cases do NOT yet
    #   meet the rule: at 1c968a85 won-touge-014 and -behind still send 16 flag updates after
    #   the initial fill, -nar 15, -twice 27 (the first wrong-way rise moved from +2.15 s to
    #   +7.2 s after creation). In the same runs the driver now banks drift score end to end
    #   (holding human=3867; 0 at 687883be and 75dfa687).
    # Intended rule: while the driver keeps moving forward along the touge route, the score logic
    # replicated to the driver keeps both route flags down; the driver still banks drift score.
    @EVT-TOU-PROPOSED-ROUTE-FLAGS
    Scenario: A forward touge run keeps the route flags down
      Given the driver races Touge 014 against the installed opponent field
      When the driver drifts forward along the route until the finish
      Then the driver's touge score logic never raises its wrong-way or route-drift flag
      And the driver's banked drift score still reaches the result

## What still needs the game

- Whether the official host also creates the score logic before or after the driver's first
  road position: our replay creates the flags without values and fills them 0.1 s later (one
  state update, present before this change too). Not covered by this rule.

## Open

- The story cases still raise the flags (see RAN). Wrong-way rises whenever our imported
  remaining distance stays above the route latch for 2 s (Delay #19 is reset only by a new
  A<B). Not traced: the cases replay the constructed `touge_014_nar:slide` drive, not an
  official touge drive, so the drive, our remaining-distance projection (race.ai.remaining),
  or both may cause it.
