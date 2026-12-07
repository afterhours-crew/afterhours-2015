# Status: DRAFT (not approved)
#
# Sources named in the evidence comments (all in the private research workspace):
#   "spec note" = research note "Pursuit specification - 2026-12-03" (section numbers given);
#   "pursuit timeline" = the police lane's row timeline of the drag capture (every creation and
#   deletion of a pursuit object, by capture row);
#   addresses are virtual addresses in the game client image;
#   EBX = installed game content; captures are named by their research names (drag ep2, drag ep4,
#   E1026 ep3, MRO ep1/ep2/ep3, TT020 ep4/ep5/ep6); times are the capture's clock in seconds unless
#   given as "+" seconds from the pursuit's creation; rows are capture row numbers.
# No scenario in this file is TRACED. How the host ends a pursuit early has not been read in the
# client, and no official capture shows a pursuit ended by a garage entry, a map travel, an event
# start or restart, or a disconnect (spec note 1.11, 7). Those cases are listed at the end of the
# file, not written as scenarios. What the evidence does establish is below: other racers'
# pursuits running at the same time, and a call from the game for a pursuit object that is
# already gone.

Feature: Police pursuit - pursuits cut short
  A pursuit ends by a bust, a surrender or an escape. This file is for a running pursuit that
  meets something else: the racer enters the garage, travels by the map, starts or restarts an
  event or leaves the session, or another racer is pursued at the same time. Overlapping
  pursuit information objects in the recordings support separate pursuits for different racers.
  A call from the game that names a pursuit object the host has already deleted is dropped.

  Background:
    Given "a racer's pursuit" is the pursuit of one racer, from its creation to its deletion
    And the recorded pursuit outcomes are busted (code 1), surrendered (code 2) and escaped (code 3)
    And "the watching object" is the object the host keeps for a racer while a cop watches it (illegalactivityplb)

  # ----------------------------------------------------------------------------------------------
  # Another racer is pursued at the same time
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED, INFERRED]: OBSERVED - drag ep2 (the racer's pursuit and its pursuit
  #   information object, PursuitInfo, created in row 41422 at 823.681; escaped at 993.081;
  #   deleted in row 50545 at 996.884): six other PursuitInfo objects are created between its
  #   creation and its outcome (rows 41613 at 827.184, 42578 at 845.688, 43915 at 871.584, 45956
  #   at 909.985, 47772 at 944.783, 48641 at 960.886), and the racer's pursuit runs on to its own
  #   escape. Pursuit timeline. INFERRED - that each of them is another racer's pursuit: the
  #   racer's own PursuitInfo is created and deleted in the rows of its own pursuit, the Cops
  #   sub-level's map goes from a player to its PursuitInfo (spec note 1.6), and the spec note
  #   reads them as other racers' pursuits (11.49 item 2: the roadblock deploys for other racers
  #   fall inside these objects' lifetimes; 64 of the 102 deploy calls in drag ep4's window are
  #   other racers').
  @PUR-INT-OTH-001
  Scenario: Another racer's pursuit starting does not end a running pursuit
    Given racer A is in a pursuit that has no outcome yet
    When a pursuit of racer B is created
    Then racer A's pursuit gets no outcome in that frame
    And racer A's pursuit is not deleted

  # Evidence [OBSERVED, INFERRED]: OBSERVED - drag ep2 (as PUR-INT-OTH-001): six other PursuitInfo
  #   objects are deleted between the creation and the outcome of the racer's pursuit (rows 42139
  #   at 837.384, 43769 at 868.784, 45491 at 901.182, 45797 at 906.884, 47689 at 943.280, 49008 at
  #   967.890), five of them created inside it, and the racer's pursuit runs on to its own escape
  #   at 993.081. Pursuit timeline. Also drag ep4: 13 other PursuitInfo objects are deleted inside
  #   its window and it ends by its own escape; MRO: another racer's PursuitInfo 2488 overlaps
  #   ep1 (spec note 11.49 item 2). INFERRED - that each is another racer's pursuit, as
  #   PUR-INT-OTH-001. How those pursuits ended (bust, surrender, escape, or the other racer
  #   leaving) is not in the capture.
  @PUR-INT-OTH-002
  Scenario: Another racer's pursuit ending does not end a running pursuit
    Given racer A and racer B have overlapping pursuits and racer A has no outcome yet
    When racer B's pursuit ends and is deleted
    Then racer A's pursuit gets no outcome in that frame
    And racer A's pursuit is not deleted

  # ----------------------------------------------------------------------------------------------
  # A call from the game for a pursuit object that is already gone
  # ----------------------------------------------------------------------------------------------

  # Evidence [INFERRED, OBSERVED]: INFERRED - from the engine's datagram handler, which drops a
  #   call to a deleted ghost (0x14411cb07, read on the client; that the host does the same rests
  #   on both ends running the same netcode). Spec note 11.41. OBSERVED - the official game keeps
  #   calling the racer's pursuit objects until the deletion reaches it: drag ep2 has an
  #   ObjectSmash report 0.1 s before the end row (spec note 11.13), MRO ep3 one at +299.592,
  #   after the outcome (+298.607) and before the game's own leave call (+302.249) (spec note
  #   11.13, 11.42 item 4). So a call can be on its way when the host deletes the object. No
  #   official row shows such a call arriving: a capture is taken at the game, not at the host.
  @PUR-INT-LATE-001
  Scenario Outline: A call from the game for a deleted <object> is dropped
    Given the host has deleted the racer's <object>
    And the game sent a call naming that object before the deletion reached it
    When the call arrives at the host
    Then the host drops the call
    And no fine is charged and no pursuit object is created because of it

    Examples:
      | object                               |
      | watching object (illegalactivityplb) |
      | pursuit (escape game mode)           |

# Not specified here, for want of exact evidence (spec note 1.11, 3, 7, 11.49):
#   - a racer entering the garage during its pursuit: not observed in any of the 34 official
#     episodes and not traced. Whether the game lets the racer do it at all is not known either;
#   - a racer travelling by the map during its pursuit: not observed, not traced. The one traced
#     consequence of a jump of more than 100 m in a frame is the roadblock record's 3.0 s
#     teleport time, in the roadblocks file;
#   - a racer starting an event during its pursuit: the event instance game mode's content holds
#     a state named BlockIfInPursuitGameModeState and the client has a host-side class of that
#     name (spec note 3; trigger trace listing at 0x14465f6ea), which reads as "an event cannot
#     start while in a pursuit"; what the state does, and to whom, is not traced, and no
#     capture shows a start tried during a pursuit. The pursuits recorded inside events began after
#     those events started (E1026 ep3 in a sprint race, MRO ep2 in a time trial, TT020 ep4 to ep6);
#   - a racer restarting an event during a pursuit: never observed, not traced;
#   - a racer leaving the session (a disconnect) during its own pursuit: what becomes of the
#     pursuit, its cops, its fine total and the racer's bank is not observed and not traced.
#     Leads, unread: the three places where the escape game mode removes a racer's roadblock
#     record (0x14466393f, 0x14466aedb, 0x14466be39; spec note 11.49 item 2) and the mode's
#     states 2 and 3 named in the pull-over file's closing list;
#   - whether any pursuit so ended reports an outcome, a result, REP or a fine: the results file
#     lists it as not observed;
#   - which of the other racers' pursuits in PUR-INT-OTH-002 ended because that racer left: the
#     capture does not say;
#   - a cop that chases racer A being taken into racer B's pursuit, and what racer A's pursuit
#     keeps then: not traced (the start file has only the rule for a cop tailing another racer);
#   - whether racer A's fine total, heat or cops change in the frame another racer's pursuit
#     starts or ends: not compared row by row for this draft; PUR-INT-OTH-001 and -002 state only
#     that the pursuit goes on;
#   - a call from the game for an object the host never created: the handler's path for it was
#     not read;
#   - owned by other files: a bust inside an event (bust file); a pursuit that begins inside an
#     event and the event's end (inside-events file); a second racer's pursuit being created
#     while one lives (start file, PUR-TRG-TRG-009); roadblocks deployed for other racers
#     (roadblocks file).
