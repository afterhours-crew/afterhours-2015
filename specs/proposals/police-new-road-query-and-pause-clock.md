# What a new speed watch starts on, and which clock the 10-second pause uses

Proposed for the owner's decision for the draft file `specs/police/pursuit-offences.feature`
(scenarios `PUR-OFF-SPD-002`, `PUR-OFF-SPD-005` and `PUR-OFF-SPD-006`). Nothing in that file was
edited. The server's behaviour is unchanged by this proposal: it already does what the scenarios
below say.

## 1. A new watch starts rested (new scenario)

The scenarios say "Given a rested road query" and do not say what a newly created one is.

Evidence [TRACED]: the road query's constructor 0x144699ab0 writes its two pause times (+0x198,
+0x1a0), its wrong-way state (+0x1b5) and distance and cached limit (+0x1b8), and never the three
durations (+0x1a8, +0x1ac, +0x1b0) or the immediate-check byte (+0x1b4). The factory 0x144698c30
passes the 472-byte allocation of 0x1437a4b20 straight to it. That wrapper resolves the creation
context's heap (0x143787cb0) and jumps (0x1437a4b4c) to the dispatcher 0x1433c2710, which switches on
the heap's kind to one of twelve allocators. The constructor, the factory, the wrapper and the
dispatcher do not clear the block. The trace stops at the dispatcher: the allocator behind it for
this heap's kind was not read. In the class's code the only accesses to +0x1b4 are the update's read
(0x1446a0ec1) and clear (0x1446a10cd).

Evidence [INFERRED]: the block is not cleared, so the official host starts each new query on
whatever its heap held there. This rests on the trace above as far as it goes and on the one opening
below that no zero-started query gives; the unread allocator could still clear the block.

Evidence [OBSERVED]: of the compared speeding openings, Stanley Shakedown's second and third
(MRO TT020 ep5, ep6) and the Outlaw Drag ones open on the eighth update of a zeroed query. Its first
(ep4) names Speeding at 102 to 104 mph on the second update: that needs a speeding duration left
over in the query's memory (FITTED: six updates left; test
`tt020_ep4_opens_on_speeding_only_from_six_updates_left_in_the_querys_memory`, whose assignment of
the recorded samples to walks is CONSTRUCTED).

Not evidence (withdrawn 2026-12-08): the Outlaw 02 roadblock pursuit (MRO ep3) opens three to six
walks before this server does. An earlier version of this proposal counted it as a second opening
that needs left-over memory. It does not show that: the official rows also fit a zero-started query
on a tracker created two walks before this server creates it (the official host published the racer's
logic before it acknowledged the recorded sighting), which is a rule that can be traced and has not
been. The test `mro_ep3_from_zeros_opens_three_walks_late_and_each_update_left_moves_it_one_walk`
only shows where this server opens from zeros and that each update left moves the opening one walk.
The story comparison of that opening is not excluded and fails (ours walk 436739, recorded 436733 to
436736).

Update (10 December 2026): rounds 28 and 29 traced what created that earlier tracker: only a received
sighting call creates one, so another connection's sighting did (INFERRED: another connected player's
client). A decision was made (option (b)) to compare that opening with the official solo opening,
walks 436738..436739; ours is 436739. See `pursuit-opening-solo-official.md`. It does not change this
proposal's evidence: MRO ep3 stays withdrawn as evidence of left-over memory.

Proposed scenario [CONSTRUCTED: the choice of zeros]:

    Scenario: A newly watched racer's speed watch starts rested
      Given a police car starts watching a racer who is already above 100 mph on a road
      When eight host updates run
      Then ExcessiveSpeeding is raised on the eighth update
      And nothing was raised on the first seven

## 2. The pause is measured on the clock each update reads (amend PUR-OFF-SPD-006)

Evidence [TRACED]: the update reads its time at 0x1446a0ba5 by calling 0x14402a810, the host's
wall timer, read live through 0x143a74450 (lock, counter read 0x14340a370, seconds 0x143408b00).
The pause compares that reading with the stored one in double precision; the durations add the
update's fixed 1/30 s.

Evidence [OBSERVED]: MRO ep3 has Speeding in the host row stamped walk 443093 and the second
ObeyingSpeedLimit after it in the row stamped 443705, 612 walks later. Rows are three walks apart,
so the two pauses took at most 614 walks; two pauses of 308 updates take 616. At least one official
pause ended on its 300th update.

Proposed wording for the scenario's precondition, the outcome unchanged: "And each host update
reads its clock exactly 1/30 s after the one before" in place of "And the host updates are exactly
1/30 s apart", with the evidence comment extended by the two paragraphs above. A host whose 300th
update reads its clock later than 10.0 s after the offence raises on the 307th (test
`the_speeding_pause_is_read_from_the_clock_of_each_update`).
