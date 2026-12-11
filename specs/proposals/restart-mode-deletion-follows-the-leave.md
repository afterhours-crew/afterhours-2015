# A Restart deletes the old race mode right after the client's leave

Proposed for the owner's approval as one addition to the approved
`specs/events/restart.feature`, after `EVT-RST-001` (and after `EVT-RST-002` and
`EVT-RST-003`, which are proposed in `restart-with-police-in-the-world.md` and
`restart-during-a-pursuit.md`). The approved file is unchanged.

Reason: `EVT-RST-001` says a Restart returns the player to the start of the race; no scenario
says when the old race mode goes. The restart checker
(`tools/story_restart_transition.py` in the research repository, rule
`L2-leave-to-mode-deletion`, bound 334 ms; rule `M-milestone-order`) holds the server to the
official order, and the chain trial of 10 December found both rules failing on server
`56722cea`, case `won-restart-007`: the old mode was deleted 550 ms after the client's leave,
in the host frame of the free-roam Leave (frame 9305). On 2 December (server `ebabd6fc`) it
was 100 ms.

Cause (READ, the server's code; OBSERVED, the trial's `server.log` and decode): since
`d61d4201` (7 December) a race reserves the roadblocks on its course and releases them when
its root state is released (`net::players::pursuits::update_roadblock_courses`). Since
`c998bd94` (6 December) every roadblock state call left through the pursuit pass's entries.
An entry with calls is taken by the session only when no earlier call still waits
(`nfs_world::session::Host::queue_replication_output` answers `Window`), and sections keep
one order with entries (`net::players::outbound`). The pass of the root's release also queues
the exit's 126 volume memberships (`world_volumes.reserve_normal` in the event step,
`net/players/events.rs`), which leave fifteen a frame, so the release entry waited nine
frames and the mode's deletion, produced one pass later, waited behind it. The memberships
themselves are not new: the run of 1 December shows the same burst (`RpcNotifications
{ count: 15, remaining: 127 }` after the exit) and the deletion queued in the pass of the
leave.

The server now queues a course's reservation and release calls as notifications
(`net::players::pursuits::queue_course_calls`); they name only the district's Cops scene.

Since round 32 the course is also held past the root's release
(`net::players::events::State::roadblock_course`): until the client's leave deletes the mode,
and at a Restart until the relocation has sent its STARTUP Leave
(`restart::Instance::course`), so that the releases no longer precede the free-roam Leave.
OBSERVED, ours on server `1ad0a6e9`, won-restart-007 row 9300 (206.350 s): STARTUP selector 1
method 1 with the participant, the ten states (value 1), Gameplay selector 45 method 4 with
the participant, Gameplay selector 18 method 1, then the volume leaves; before, the states
went in row 9294, ahead of the bank, the poll and the 22 checkpoint disables. OBSERVED, official
E994 run 02, three ends of the same course (states on the Cops scene 296, 32-bit value 1,
selectors 26, 29, 32, 41, 72, 106, 145, 155 in that order each time):

| End | Root's release | Client's leave | Deletion | The eight states, value 1 |
| --- | --- | --- | --- | --- |
| Restart (mode 697) | row 7021, 137.684 s | row 7022 | row 7025, 137.782 s | rows 7066 and 7070 (138.581 s, 138.682 s), right after the free-roam Leave; three of them before Gameplay selector 18 method 1 |
| Abandon (mode 963) | row 10026, 196.685 s | row 10027 | row 10031, 196.787 s | rows 10085 and 10091 (197.686 s, 197.787 s), right before the route's checkpoint disables (scene 313, method 1) |
| Finish (mode 1503) | row 23617, 458.402 s | row 23619 | row 23623, 458.498 s | row 27031 (525.704 s), one frame after the racers' participants are deleted (row 27024), right before the checkpoint disables |

No roadblock state lies between a root's release and the mode's deletion in any of the three.

## Proposed scenario

    # Evidence [OBSERVED, READ]: OBSERVED - official E994 run 02 (decode of the chain trial,
    #   rows 7016-7074, 137.583 s to 138.782 s): row 7016 the local exits and the first six
    #   bank calls (Gameplay selectors 58, 66, 67, 65, 63, 64, 69 bits, continued in row 7021);
    #   row 7021 the root's release (mode selector 0 method 1), three scene calls and the first
    #   four of 126 volume memberships (method 0, 37 bits, the player's participant, value
    #   `...011`); row 7022 (137.698 s) the client's leave (mode selector 0 method 0); row 7025
    #   (137.782 s, 84 ms later) fifteen more memberships and the deletion of the mode (ghost
    #   697); row 7030 fifteen memberships and the deletion of the five racers' participants
    #   (690-694); rows 7035-7060 the memberships go on, fifteen a frame; row 7066 (138.581 s)
    #   the last three, then selector 0 method 1 on scene 188, four calls to the deleted mode
    #   (selector 0 method 7; 5 method 1; 12 method 0; 0 method 4), STARTUP selector 1 method 1
    #   and Gameplay selector 45 method 4 with the participant (the free-roam Leave), and five
    #   roadblock states (Cops scene selectors 26, 29, 32, 41, 72, method 0, 37 bits, value 1);
    #   row 7070 (138.682 s) three more roadblock states (106, 145, 155), Gameplay selector 18
    #   method 1 and six bank calls. The official host sends no roadblock state between the
    #   leave and the deletion.
    #   OBSERVED - ours, trial of 10 December (server 56722cea, won-restart-007 rows
    #   9267-9307): the same 126 memberships (value 0) in rows 9267-9296, the client's leave in
    #   row 9272, six bank calls in row 9296, ten roadblock states (selectors 26, 29, 32, 41,
    #   64, 72, 94, 106, 145, 155, value 1) in row 9300, and the mode with its five racers'
    #   participants deleted in row 9305, 550 ms after the leave.
    #   READ - `net::players::pursuits::queue_course_calls` and the session's rule above.
    @EVT-RST-004
    Scenario: Restart deletes the old race mode right after the client leaves it
      Given a restartable road race is in progress
      And the race holds roadblocks on its course
      When the player chooses Restart
      And the game leaves the old race mode
      Then the server deletes the old race mode in its next frame
      And the roadblocks of the course are released right after the player has left free roam

Tests: `net::players::events::tests::restart_roadblocks::
a_restarted_modes_deletion_is_not_held_behind_its_courses_roadblock_release` (the event step,
the pursuit step, the world loop's flush and a real session: with 130 earlier calls waiting,
the mode's deletion reaches the session in the pass of the leave, and the course's
reservation is a notification, the root's pass releases nothing, and the release is a
notification of the pass that sends the relocation's STARTUP Leave, directly after that call);
`restart_roadblocks::with_output::
a_release_in_a_pass_with_other_output_is_a_notification_produced_before_that_passes_entries`
(the pursuit pass's second queueing site: a release in a pass that also creates a pursuit);
`net::players::events::tests::ai::joining_and_leaving_the_mode_reserves_and_releases_its_roadblocks`
(an abandoned race: nothing at the root's release, the release at the client's leave). Story
case `won-restart-007` with `tools/story_restart_transition.py --mode ours` in the research
repository.

## Two readings of the official release (round 33; the round 32 review's second occurrence)

The scenario step above ("released right after the player has left free roam") is ONE reading of
one sample, the Restart. It is INFERRED, not a rule read from the host. The three official ends
(E994 run 02, rows as the round 32 review printed them with its own reader) allow two readings:

1. After the free-roam Leave. Restart row 7066: #8 and #9 are the two Leave calls (STARTUP
   selector 1 method 1, Gameplay selector 45 method 4), #10 to #14 and row 7070 #0 to #2 the eight
   states. This is what the server builds (the Restart-only hold `restart::Instance::course`).
   It says nothing about an end without a Leave.
2. With the mode's deferred teardown, once no racer of the mode remains. Restart row 7066: #3 to
   #7 are five calls to the already deleted mode's objects (sublevel 188 `s0 m1`, mode `s0 m7`,
   `s5 m1`, `s12 m0`, `s0 m4`), 0.799 s after the deletion (137.782 to 138.581), and the states
   follow in that row. Abandon (no free-roam Leave): the same five calls are row 10078 #10 to #14
   (197.586 s) and the states are the next host row, 10085 #8 to #13 and 10091 #0 and #1, 0.899 s
   after the deletion (196.787), right before the route's checkpoint disables. Finish: the racers
   stay 67 s; the states are row 27031 (#3 to #10), one frame after the racers' participants are
   deleted (row 27024), right before the checkpoint disables.

The abandon rows fit only the second reading (there is no Leave to follow). The second reading
fits all three ends as "the course is released when the event's teardown runs": with the queue
tail about 0.8 to 0.9 s after the deletion when no racer is left (Restart, abandon), and when
the last racer has gone (finish). In the Restart the Leave calls may stand between the tail and
the states only because the relocation leaves free roam in that row.

Not built in round 33 (lane prog): the second reading as the one rule. What it needs: the course
held by the event's teardown (`net::players::events::teardown`: `State::roadblock_course` would
return the left mode's course while its `Teardown` waits) for the finish and the abandon; a
teardown entry for an end without racers, 0.8 s after the deletion (ours has none: the
checkpoint disables go in the pass of the leave); and at a Restart the same wait in place of the
STARTUP Leave anchor. The five tail calls to the deleted mode are not sent by this server (their
target is gone). Until then the server's Restart anchor stays, labelled INFERRED, and the
finished and abandoned courses are released at the client's leave (0.8 to 67 s early).
Timing today: ours releases 500 ms after the client's leave at a Restart, the official host
883 ms.

## Not built, and differences that stay open

- At a Restart the official host sends the eight states after both calls of the free-roam
  Leave (row 7066: STARTUP selector 1 method 1, Gameplay selector 45 method 4, then the
  states; Gameplay selector 18 method 1 after the last three in row 7070). Ours sends them
  between the two: after the STARTUP call, which the relocation queues in the event pass, and
  before Gameplay selector 45 method 4, which the world activation pass
  (`net/players/activation.rs`) queues with selector 18 method 1 after the pursuit pass. One
  call early. Not built.
- A finished or abandoned race: the official host releases the course with the route's
  checkpoint disables, right before them (abandon rows 10085-10091, 0.9 s after the deletion;
  finish row 27031, 67.2 s after the deletion, when the racers' participants have gone). Ours
  releases at the client's leave, and after the disables it sends in that pass. Not built:
  the course would have to be held by the event's teardown
  (`net::players::events::teardown`).
- At a Restart ours sends the route's 22 checkpoint disables (scene 154, method 1, selectors
  106, 78, 73, 107-112, 136-138, 79, 74, 75, 104, 113, 80, 76, 81, 77, 105) before the
  free-roam Leave (won-restart-007 rows 9298-9300). The official Restart rows 7021-7074 hold no
  call on that scene (313 there); the official host sends those disables at the abandon (row
  10091 on) and at the finished race's teardown (row 27031 on). Open.
- Ours releases ten roadblocks for this course, the official host eight (ours also selectors
  64 and 94). This is not the official host's random draw: the official host reserves the same
  eight in 3 of 3 starts of the course (value 4: rows 4891 and 4896, 7901 and 7905, 14176, in
  the order 41, 26, 29, 72, 106, 32, 155, 145) and releases the same eight in 3 of 3 ends.
  The reservation itself (`reserve_route`) is outside this change. Open.
- The last five bits of the 37-bit calls. Ours always sends 00000. Official: the eight states
  at the Restart 00000, and the same eight again 1.2 s later with 10010 (row 7128, 139.783 s;
  ours sends no second set); at the abandon and at the finish 00011; the 126 memberships
  00011 with the 32-bit value 0 (the "value `...011`" of the first report is these five bits,
  not the word). What the five bits carry is not traced. Open.
- The deletion's frame. Official host rows are 100 ms apart and the mode goes in the frame
  after the leave (row 7022 at 137.698 s, row 7025 at 137.782 s: 84 ms). Ours are 50 ms apart:
  the leave is client row 9271 (205.850 s), host row 9272 (205.900 s) carries no deletion and
  the mode goes in row 9274 (205.950 s), the second host frame, 100 ms. Inside the bound
  (334 ms); whether the pass that reads the leave could reach the frame of row 9272 is not
  examined. Open.
- From the Restart request to the teleport ours takes 1,850 ms, the official host 3,882 ms
  (milestones of `tools/story_restart_transition.py`: ours choice-frame 100, local-exits 400,
  client-leave 450, mode-deleted 550, free-roam-leave 950, teleport 1,850; official 105, 383,
  498, 582, 1,381, 3,882). Open.
- The official host deletes the racers' participants one frame after the mode (row 7030);
  ours deletes them in the mode's frame, as `events.rs` records for E1023 (4 of 4). The two
  records disagree; neither is changed here.
- The official host's first six bank calls precede the memberships (rows 7016-7021) and carry
  values; ours follow the memberships (row 9296 in the trial). Unchanged since 1 December.
- Other calls of the pursuit pass (a live pursuit's) still leave as entries. A Restart during
  a pursuit can hold the mode's deletion behind such an entry in the same way; no decoded
  official Restart has a pursuit (`restart-during-a-pursuit.md`).

## Effect of the queueing change on other cases (round 31)

Every case with a race whose course holds roadblocks moved on the wire. Two findings of the
round-31 review that the first write-up had wrong:

- circuit-and-time-trial: the ghost events are the same multiset, with 4 of 1,165 out of
  place: an ambient traffic car's deletion (wander goal, vehicle, actor, participant) now
  follows the time trial's countdown creation (1173.600 s then 1173.750 s; before 1173.700 s
  then 1174.000 s).
- won-time-trial-020-nar: two calls fewer on the free-roam
  `drivingstylescoringparticipantlogic` created at the result (object 514, created 227.600 s).
  OBSERVED, trial of 10 December (server `56722cea`): selector 9 method 1 at 227.650 s;
  selector 4 method 1 and method 2 together in row 12771 (228.300 s); selector 4 method 1 again
  at 228.400 s; selector 4 method 2 at 233.150 s. OBSERVED with the queueing change (round 31
  review; again on server `1ad0a6e9`, rows 12721-13084): selector 9 method 1 at 227.650 s, one
  selector 4 method 1 at 228.350 s, selector 4 method 2 at 233.150 s; every call 5 bits, 00000,
  no reference. OBSERVED, official mro-easy, the logic created after time trial 020 (object
  7422, row 158220, 3041.280 s): selector 4 method 1 in row 158268 (3042.179 s, 0.90 s after
  the creation; ours 0.75 s), a Fire [57] on entity 12 in row 158509 (3046.780 s), selector 4
  method 2 in row 158519 (3046.981 s, 5.70 s after the creation; ours 5.55 s); 5 bits, 00000,
  no reference. The selector 4 calls now equal the official ones in number, method and
  argument. OBSERVED in the trial's `server.log` (lines 10431-10486): the course's release entry
  (`notifications=5 records=2`) was taken only after nine frames of fifteen calls each
  (`RpcNotifications` from `remaining: 129` down to `remaining: 9`), with every section
  produced meanwhile behind it; the doubled pair sits in the two frames after that. Which rule of the scoring pass sends selector 4, and why the hold
  doubled it, was not read in the code: the link is INFERRED from the timing. Still different
  from the official rows: ours sends selector 9 method 1 right after the creation (the
  official logic gets no selector 9 call in the row's window) and no Fire [57]. Open.

## The server's own bound

The pursuit pass queues a course's calls only when the listener's call queue has room for all
of them (`nfs_world::session::MAX_RPC_QUEUE`, 2,048, READ); otherwise the whole pass is left
for the next one, as it is when the entry queue is full. This is the server's rule, not an
official row. Test: `restart_roadblocks::a_full_call_queue_defers_the_courses_reservation_whole`.
