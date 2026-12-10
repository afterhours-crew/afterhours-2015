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
      And the roadblocks of the course are released after the volume memberships of the exit

Tests: `net::players::events::tests::restart_roadblocks::
a_restarted_modes_deletion_is_not_held_behind_its_courses_roadblock_release` (the event step,
the pursuit step, the world loop's flush and a real session: with 130 earlier calls waiting,
the mode's deletion reaches the session in the pass of the leave, and the course's
reservation and release are notifications). Story case `won-restart-007` with
`tools/story_restart_transition.py --mode ours` in the research repository.

## Not built, and differences that stay open

- The official host sends the course's releases right after the free-roam Leave (row 7066:
  Gameplay selector 45 method 4, then the roadblock states). Ours queues them at the root's
  release, so they leave after the memberships and before the free-roam Leave. INFERRED from
  the official order: the official host releases the course when the mode ends, not at the
  root's release. Not built.
- Ours releases ten roadblocks for this course, the official host eight (ours also selectors
  64 and 94). The reservation itself (`reserve_route`) is outside this change.
- The official memberships carry the value `...011`, ours 0. Not examined here.
- The official host deletes the racers' participants one frame after the mode (row 7030);
  ours deletes them in the mode's frame, as `events.rs` records for E1023 (4 of 4). The two
  records disagree; neither is changed here.
- The official host's first six bank calls precede the memberships (rows 7016-7021) and carry
  values; ours follow the memberships (row 9296). Unchanged since 1 December.
- Other calls of the pursuit pass (a live pursuit's) still leave as entries. A Restart during
  a pursuit can hold the mode's deletion behind such an entry in the same way; no decoded
  official Restart has a pursuit (`restart-during-a-pursuit.md`).

## The server's own bound

The pursuit pass queues a course's calls only when the listener's call queue has room for all
of them (`nfs_world::session::MAX_RPC_QUEUE`, 2,048, READ); otherwise the whole pass is left
for the next one, as it is when the entry queue is full. This is the server's rule, not an
official row. Test: `restart_roadblocks::a_full_call_queue_defers_the_courses_reservation_whole`.
