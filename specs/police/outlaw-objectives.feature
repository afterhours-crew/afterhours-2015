# Status: DRAFT (not approved)
#
# Sources named in the evidence comments (all in the private research workspace):
#   "spec note" = research note "Pursuit specification - 2026-12-03" (section numbers given);
#   "phone census" = research note "Post-Amy takeover map appendix 9 - phone messages and shop
#   unlocks" (section 4.1, the official phone calls of E1026);
#   "outlaw01 graph", "outlaw02 graph", "helper graph" = the installed game content's chapter
#   graphs gameplay/progression/missionchapters/outlaw01 and outlaw02 and the prefab
#   gameplay/outlawprogressionhelper (#n is a node of that graph);
#   captures are named by their research names (E1026 ep3/ep4, drag ep1/ep2/ep3/ep4, Manu,
#   MRO ep2/ep3); times are the capture's seconds; rows are capture row numbers.
# INFERRED "from the graph" in this file means: the installed graph is read exactly (nodes,
# links and constants), but the client code that runs those nodes (the result reporter, the
# score filter, the gates) is not traced, and neither are the score values a pursuit reports
# (spec note 1.11, 7).
# TRACED in this file means the spec note records the behaviour as traced in the client; the
# draft's author read the graphs and the notes, not the disassembly.
# Row times are the client capture's times; two rows of one capture are compared with each other,
# never with a host time.

Feature: Outlaw objectives completed by pursuits
  Four objectives of the Outlaw story are completed by police pursuits: in Outlaw 01 a pursuit
  with at least 750 in fines, then an escape from a chase of at least 2 minutes, then an escape
  with at least 2,500 in fines; in Outlaw 02 an escape after smashing 2 roadblocks. A pursuit
  counts only while its objective is active and, for the last three, only once the player has
  read the objective's invitation.

  Background:
    Given a player whose story holds the Outlaw 01 and Outlaw 02 chapters
    And "the fines objective" is Outlaw 01's first pursuit objective (content name "1000 fines"; its text shows 750)
    And "the 2-minute objective" is Outlaw 01's "Obj02 2 min chase and escape"
    And "the 2,500 objective" is Outlaw 01's "Obj03 2500 fine chase and escape"
    And "the roadblock objective" is Outlaw 02's "Obj01 2 Roadblocks escape"
    And "a pursuit's result" is what a finished pursuit reports to the story: how it ended (escaped, busted or surrendered), its fine total and its time
    And "the fine total" is every fine of the pursuit, the fines it was created with included
    And "smashed roadblocks" is the count of smashed roadblocks the chapter sees (RoadblockSmash count)
    And "the invitation is read" means the client has reported that the player opened the objective's invitation message on the phone

  # ----------------------------------------------------------------------------------------------
  # Outlaw 01: the fines objective (750)
  # ----------------------------------------------------------------------------------------------

  # Evidence [INFERRED]: from the outlaw01 graph: result reporter #53 (the /Pursuits details)
  #   -> ScoreResultFilter #66 (finescoretag, GreaterOrEqual, its score input fed by Int #48 =
  #   750) -> gatebyproperty #11 -> the objective's Complete. Spec note 5.
  @PUR-OBJ-FIN-001
  Scenario: A pursuit with a fine total of exactly 750 completes the fines objective
    Given the fines objective is active
    When a pursuit ends escaped with a fine total of 750
    Then the fines objective is completed

  # Evidence [INFERRED]: as PUR-OBJ-FIN-001 (the filter is GreaterOrEqual against 750).
  @PUR-OBJ-FIN-002
  Scenario: A pursuit with a fine total of 749 does not complete the fines objective
    Given the fines objective is active
    When a pursuit ends escaped with a fine total of 749
    Then the fines objective is not completed
    And it stays active

  # Evidence [OBSERVED, INFERRED]: OBSERVED - E1026 ep3 (mode 2386, created 447.294): created
  #   with fines of 500 (snapshot entry Racing 500), 310 more in fine calls, escaped at 476.995;
  #   the objective's completion is row 24599 at 476.894. INFERRED - that the compared score is
  #   the total of 810: neither 500 nor 310 alone reaches 750, the fine score itself is not
  #   traced. Spec note 5, 8 (result scores).
  @PUR-OBJ-FIN-003
  Scenario: An escape with a fine total of 810 completes the active fines objective
    Given the fines objective is active
    When a pursuit with a fine total of 810 ends escaped
    Then the fines objective is completed

  # Evidence [INFERRED]: from the outlaw01 graph: no filter on the pursuit's outcome lies between
  #   reporter #53 and the completion (the outcome filters #65 and #68 come after #66 and feed
  #   only the feedback messages). Spec note 5 ("busted or escaped"). No official pursuit that
  #   ended busted while this objective was active is recorded.
  @PUR-OBJ-FIN-004
  Scenario: A busted pursuit's fines count towards the fines objective too
    Given the fines objective is active
    When a pursuit ends busted with a fine total of 1,200
    Then the fines objective is completed

  # Evidence [INFERRED]: from the outlaw01 graph: reporter #53's Enabled input and gate #11's
  #   Bool are the objective's IsActive alone; no MessageRead output feeds reporter #53 or gate #11. The
  #   other three objectives' reporters wait for an invitation's read (PUR-OBJ-GATE-002).
  @PUR-OBJ-FIN-005
  Scenario: The fines objective needs no invitation
    Given the fines objective is active
    And the player has read no message on the phone
    When a pursuit ends escaped with a fine total of 810
    Then the fines objective is completed

  # ----------------------------------------------------------------------------------------------
  # Outlaw 01: the 2-minute objective
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED, INFERRED]: OBSERVED - drag ep2 (mode 2381): created 823.681, the chase
  #   went live at 832.583, escaped (outcome code 3) at 993.081; the objective's completion is in
  #   the same row, 50340. Its invitation was read before (E1026: sent 537.192, read 541.246).
  #   INFERRED - from the outlaw01 graph: helper #13 forwards a result whose pursuit result
  #   score is 3 or more (helper graph filter #4) to ScoreResultFilter #64 (timescoretag,
  #   GreaterOrEqual, Int #46 = 120) -> Complete. Spec note 5, 8.
  @PUR-OBJ-TIME-001
  Scenario: Escaping a chase of more than 2 minutes completes the 2-minute objective
    Given the 2-minute objective is active and its invitation is read
    And a pursuit has lasted 169.4 s since its creation and 160.5 s since the chase went live
    When that pursuit ends escaped
    Then the 2-minute objective is completed

  # Evidence [INFERRED]: from the outlaw01 graph: filter #64 needs a time score of 120 or more;
  #   a result that fails it reaches no Complete. No official escape shorter than 120 s while
  #   this objective was active is recorded. 90.0 s is chosen below 120 s whether the time is
  #   counted from the creation or from the chase going live (not traced, see the closing list).
  @PUR-OBJ-TIME-002
  Scenario: Escaping a chase shorter than 2 minutes does not complete the 2-minute objective
    Given the 2-minute objective is active and its invitation is read
    And a pursuit has lasted 90.0 s since its creation
    When that pursuit ends escaped
    Then the 2-minute objective is not completed
    And it stays active

  # Evidence [INFERRED]: from the helper graph: only filter #4 (pursuitresultscoretag
  #   GreaterOrEqual 3, the escaped branch) forwards the result to the time filter; filter #5
  #   (LessOrEqual 2) leads to the "lost" message only. That a bust reports a score of 2 or
  #   less: outcome code 1 (spec note 1.11, inferred), and the official busts take the "lost"
  #   branch (PUR-OBJ-MSG-002). No official bust while this objective was active is recorded.
  @PUR-OBJ-TIME-003
  Scenario: Getting busted after 2 minutes does not complete the 2-minute objective
    Given the 2-minute objective is active and its invitation is read
    And a pursuit has lasted 169.4 s since its creation and 160.5 s since the chase went live
    When that pursuit ends busted
    Then the 2-minute objective is not completed
    And it stays active

  # Evidence [OBSERVED, INFERRED]: OBSERVED - E1026 ep4 (mode 3059): the objective was active
  #   with its invitation read (541.246); the pursuit ended surrendered (outcome code 2) at
  #   582.695, row 30173; the objective was not completed there (it was completed by drag ep2,
  #   row 50340, in a later recording). INFERRED - from the helper graph: a surrendered result
  #   passes filter #5 (LessOrEqual 2), not #4. Spec note 1.2, 1.11.
  @PUR-OBJ-TIME-004
  Scenario: A surrendered pursuit does not complete the 2-minute objective
    Given the 2-minute objective is active and its invitation is read
    When a pursuit ends surrendered
    Then the 2-minute objective is not completed
    And it stays active

  # ----------------------------------------------------------------------------------------------
  # Outlaw 01: the 2,500 objective
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED, INFERRED]: OBSERVED - drag ep4 (mode 6328, created 1465.094): fine total
  #   23,040 (275 at creation, 22,765 in fine calls), escaped (code 3) at 2830.203; the
  #   objective's completion is row 145830 at 2830.403. INFERRED - from the outlaw01 graph:
  #   helper #7 (escaped branch) -> ScoreResultFilter #63 (finescoretag, GreaterOrEqual, Int #47
  #   = 2500) -> gatebyproperty #10 -> Complete. Spec note 5, 11.1.
  @PUR-OBJ-BIG-001
  Scenario: Escaping with a fine total of 23,040 completes the 2,500 objective
    Given the 2,500 objective is active and its invitation is read
    When a pursuit ends escaped with a fine total of 23,040
    Then the 2,500 objective is completed

  # Evidence [INFERRED]: as PUR-OBJ-BIG-001 (the filter is GreaterOrEqual against 2500). No
  #   official escape near the limit is recorded.
  @PUR-OBJ-BIG-002
  Scenario: Escaping with a fine total of exactly 2,500 completes the 2,500 objective
    Given the 2,500 objective is active and its invitation is read
    When a pursuit ends escaped with a fine total of 2,500
    Then the 2,500 objective is completed

  # Evidence [INFERRED]: as PUR-OBJ-BIG-002.
  @PUR-OBJ-BIG-003
  Scenario: Escaping with a fine total of 2,499 does not complete the 2,500 objective
    Given the 2,500 objective is active and its invitation is read
    When a pursuit ends escaped with a fine total of 2,499
    Then the 2,500 objective is not completed
    And it stays active

  # Evidence [OBSERVED, INFERRED]: OBSERVED - drag ep3 (mode 4602): fine total 2,640 (2,590 in
  #   fine calls), busted (code 1) at 1285.486, row 65648; the objective was not completed there,
  #   drag ep4 completed it later (row 145830). The bust row carries the objective's "lost"
  #   message (PUR-OBJ-MSG-002). INFERRED - from the helper graph: a busted result does not pass
  #   filter #4; and, since only the enabled helper #7 sets that message off, that the objective
  #   was active with its invitation read at the bust (the read itself is not looked up in the
  #   capture). Spec note 1.2, 5.
  @PUR-OBJ-BIG-004
  Scenario: Getting busted with a fine total above 2,500 does not complete the 2,500 objective
    Given the 2,500 objective is active and its invitation is read
    When a pursuit ends busted with a fine total of 2,640
    Then the 2,500 objective is not completed
    And it stays active

  # ----------------------------------------------------------------------------------------------
  # Outlaw 02: the roadblock objective
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED, TRACED, INFERRED]: OBSERVED - MRO ep3 (mode 5418, created 2462.069):
  #   exactly two RoadblockSmash fines (action 14), fine total 8,470, escaped (code 3) at
  #   2760.676; the objective's completion is row 143214 at 2760.577. Its invitation was read
  #   before (Manu, 582.842). TRACED - the chapter's count (interface field 585783473) is the
  #   RoadblockSmash entry of the client's per-action field table (key 14 -> 0x22ea58b1, built at
  #   0x1445fb0df-0x1445fb11a; spec note 11.38). INFERRED - from the outlaw02 graph: reporter
  #   #60 -> ScoreResultFilter #72 (pursuitresultscoretag GreaterOrEqual 3) -> EventGate #45 ->
  #   Complete; CompareInt #37 (A = the count, B = Int #52 = 2), run when the count changes
  #   (PropertyChanged #17), opens the gate on A=B and A>B and closes it on A<B. Spec note 1.8, 5.
  @PUR-OBJ-RBL-001
  Scenario: Escaping after smashing 2 roadblocks completes the roadblock objective
    Given the roadblock objective is active and its invitation is read
    And a pursuit's count of smashed roadblocks is 2
    When that pursuit ends escaped
    Then the roadblock objective is completed

  # Evidence [INFERRED]: from the outlaw02 graph: EventGate #45 starts closed (Default False)
  #   and CompareInt #37 closes it while the count is below 2, so the escaped result passes
  #   nothing on. No official escape with one smashed roadblock while this objective was active
  #   is recorded.
  @PUR-OBJ-RBL-002
  Scenario: Escaping after smashing 1 roadblock does not complete the roadblock objective
    Given the roadblock objective is active and its invitation is read
    And a pursuit's count of smashed roadblocks is 1
    When that pursuit ends escaped
    Then the roadblock objective is not completed
    And it stays active

  # Evidence [INFERRED]: from the outlaw02 graph: CompareInt #37's A>B output opens EventGate #45
  #   as A=B does. No official escape with more than two smashed roadblocks while this objective
  #   was active is recorded.
  @PUR-OBJ-RBL-003
  Scenario: Escaping after smashing 3 roadblocks completes the roadblock objective
    Given the roadblock objective is active and its invitation is read
    And a pursuit's count of smashed roadblocks is 3
    When that pursuit ends escaped
    Then the roadblock objective is completed

  # Evidence [INFERRED, OBSERVED]: INFERRED - from the outlaw02 graph: only a result that passes
  #   filter #72 (pursuit result score 3 or more, escaped) enters the gate; a busted result
  #   passes #74 (LessOrEqual 2), which leads to the "lost" message only. OBSERVED - MRO ep2
  #   (mode 2926): the objective was active with its invitation read (Manu, 582.842), the
  #   pursuit ended busted at 608.949 (row 30927) and the objective was completed only by MRO
  #   ep3 (row 143214); how many roadblocks ep2 smashed is not recorded.
  @PUR-OBJ-RBL-004
  Scenario: Getting busted after smashing 2 roadblocks does not complete the roadblock objective
    Given the roadblock objective is active and its invitation is read
    And a pursuit's count of smashed roadblocks is 2
    When that pursuit ends busted
    Then the roadblock objective is not completed
    And it stays active

  # ----------------------------------------------------------------------------------------------
  # Active, and the invitation read
  # ----------------------------------------------------------------------------------------------

  # Evidence [INFERRED, OBSERVED]: from the graphs: every reporter reports only while its Enabled input
  #   holds, and that input needs the objective's IsActive: outlaw01 #53 (IsActive of the fines
  #   objective, and gate #11's Bool), helpers #13 and #7 (syncedand #2 and #3, input In2 =
  #   IsActive; gate #10's Bool = syncedand #3), outlaw02 #60 (syncedand #3, In2 = IsActive).
  #   Spec note 5. Drag ep4 escaped with four RoadblockSmash fines before Outlaw 02's objective
  #   became active; that objective completed only in MRO ep3 (sections 11.34–11.35).
  @PUR-OBJ-GATE-001
  Scenario Outline: A pursuit completes nothing while the <objective> is not active
    Given the <objective> is not active and not completed
    When a pursuit ends escaped with <result>
    Then the <objective> is not completed
    And it is still not active

    Examples:
      | objective           | result                                                       |
      | fines objective     | a fine total of 810                                          |
      | 2-minute objective  | 169.4 s since creation and 160.5 s since the chase went live |
      | 2,500 objective     | a fine total of 23,040                                       |
      | roadblock objective | 2 smashed roadblocks                                         |

  # Evidence [INFERRED, OBSERVED]: INFERRED - from the graphs: the reporters of these three
  #   objectives are enabled by a syncedand of the objective's IsActive (In2) and the MessageRead
  #   output (1056530460) of its invitation's sender (In1): outlaw01 #2 with sender #78
  #   (outlaw_01_obj02_msg_invite_01) for helper #13, outlaw01 #3 with sender #77
  #   (outlaw_01_obj03_msg_invite_01) for helper #7 and gate #10, outlaw02 #3 with sender #93
  #   (outlaw_02_obj01_msg_invite_01) for reporter #60. OBSERVED - the recorded reads precede
  #   the completions (2-minute: read 541.246 in E1026, completed by drag ep2 in a later
  #   recording; roadblock: read 582.842 in Manu, completed by MRO ep3 in a later recording).
  #   No official pursuit is recorded that met a condition while the invitation was unread.
  @PUR-OBJ-GATE-002
  Scenario Outline: A pursuit does not complete the <objective> before its invitation is read
    Given the <objective> is active
    And its invitation has been sent but is not read
    When a pursuit ends escaped with <result>
    Then the <objective> is not completed
    And it stays active

    Examples:
      | objective           | result                                                       |
      | 2-minute objective  | 169.4 s since creation and 160.5 s since the chase went live |
      | 2,500 objective     | a fine total of 23,040                                       |
      | roadblock objective | 2 smashed roadblocks                                         |

  # ----------------------------------------------------------------------------------------------
  # When the completion is told
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED]: the four official completions against the pursuit's outcome row:
  #   E1026 ep3 completion row 24599 at 476.894, escaped (code 3) at 476.995 (0.101 s before);
  #   drag ep2 both in row 50340 at 993.081; MRO ep3 completion row 143214 at 2760.577, code 3
  #   at 2760.676 (0.099 s before); drag ep4 code 3 at 2830.203, completion row 145830 at
  #   2830.403 (0.200 s after). What decides the order is not traced. Spec note 5.
  @PUR-OBJ-ORD-001
  Scenario Outline: An objective completion can be reported before, with or after its escape
    Given the recorded pursuit <episode> with an active objective that its escape completes
    When the client receives that pursuit's outcome
    Then the completion occurs <order> the outcome in the recording

    Examples:
      | episode   | order               |
      | E1026 ep3 | before              |
      | drag ep2  | in the same row as  |
      | MRO ep3   | before              |
      | drag ep4  | after               |

  # ----------------------------------------------------------------------------------------------
  # Messages that answer a pursuit's result
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED, INFERRED]: OBSERVED - E1026: the message
  #   outlaw_01_obj01_msg_feedback_escaped_01 is added to the phone at 476.894 (phone census
  #   4.1), the capture time of the fines objective's completion row 24599, at E1026 ep3's
  #   escape; the census gives the time, not the row number.
  #   INFERRED - from the outlaw01 graph: the result that passed #66 goes on to filter #68
  #   (pursuit result score 3 or more), whose pass sets Bool #34, the SendMessage input of
  #   sender #84.
  @PUR-OBJ-MSG-001
  Scenario: An escape that completes the fines objective is answered with the "escaped" message
    Given the fines objective is active and its escaped message has not already been sent
    When a pursuit ends escaped with a fine total of 810
    Then the message "outlaw_01_obj01_msg_feedback_escaped_01" is added to the player's phone
    And its recorded time is the time of the objective's completion

  # Evidence [OBSERVED, INFERRED]: OBSERVED - the "lost" message is in the outcome's row:
  #   E1026 ep4, surrendered (code 2) at 582.695, row 30173 (also phone census 4.1); drag ep3,
  #   busted (code 1) at 1285.486, row 65648; MRO ep2, busted at 608.949, row 30927. INFERRED -
  #   from the graphs: the helper's "lost" output (helper graph filter #5, pursuit result score
  #   2 or less) sets Bool #31 / #32 of the outlaw01 graph, the SendMessage inputs of senders #79
  #   / #80; outlaw02 filter #74 (2 or less) sets Bool #34 for sender #94. The reporters are
  #   enabled as in PUR-OBJ-GATE-002. Spec note 1.2.
  @PUR-OBJ-MSG-002
  Scenario Outline: A lost pursuit is answered with the objective's "lost" message
    Given the <objective> is active and its invitation is read
    And the objective's lost message has not already been sent
    When a pursuit ends <outcome>
    Then the message "<message>" is added to the player's phone
    And it is added in the frame that tells the pursuit's outcome

    Examples:
      | objective           | outcome     | message                                           |
      | 2-minute objective  | surrendered | outlaw_01_obj02_msg_invite_retry_lost_busted_01   |
      | 2,500 objective     | busted      | outlaw_01_obj03_msg_invite_retry_lost_busted_01   |
      | roadblock objective | busted      | outlaw_02_obj01_msg_feedback_lost_busted_01       |

  # Evidence [OBSERVED]: E1026 ep4: pursuit created at 580.398, surrendered at 582.695; the row of its
  #   outcome (30173, 582.695) carries the "lost, busted" message and not
  #   outlaw_01_obj02_msg_invite_retry_lost_tooshort_01, which the outlaw01 graph hangs on the
  #   escaped branch (filter #67, time below 120). Spec note 1.2, 1.11.
  @PUR-OBJ-MSG-003
  Scenario: A surrendered pursuit is not answered with the "too short" message
    Given the 2-minute objective is active and its invitation is read
    When a pursuit ends surrendered 2.297 s after its creation
    Then the message "outlaw_01_obj02_msg_invite_retry_lost_tooshort_01" is not added to the player's phone

# Not specified here, for want of exact evidence (spec note 1.11, 5, 7, 8, 11.38):
#   - the pursuit's time as the 2-minute objective compares it: whether it counts from the
#     creation or from the chase going live, and in whole seconds or fractions, is not traced;
#     drag ep2 passes either way (169.4 s and 160.5 s), so the behaviour at exactly 120 s is open;
#   - the score a pursuit reports for its outcome: made by the client's result controller, not
#     traced; the graphs only say that 3 or more is "escaped" and 2 or less is "lost";
#   - whether a surrendered pursuit can complete the fines objective: the graph has no outcome
#     filter there, but no surrendered pursuit with a fine total of 750 or more is recorded;
#   - whether a smash whose fine is refused counts as a smashed roadblock (the reader of the
#     client's per-action table is not traced), and when the count goes back to zero, so whether
#     roadblocks smashed in an earlier pursuit count;
#   - whether a result reported while the invitation was unread is remembered once it is read:
#     the graph has no node that keeps it, the reporter's code is not traced;
#   - Outlaw 02 sender #96, outlaw_02_obj02_msg_feedback_lost_busted_01, is wired through
#     the bustedinevent prefab; the triggering event behaviour is open (spec note 11.27);
#   - the other authored result messages: the "too short" message after an escape of less than
#     120 s, the "busted" answer of the fines objective, and the messages after the completing
#     escapes of the 2-minute, 2,500 and roadblock objectives: authored in the graphs, no
#     official row is recorded in the notes this draft read;
#   - that a result message is sent once only (drag ep1 ended surrendered at 792.979 with the
#     2-minute objective still active and no message followed; it fits a once-only sender, not
#     traced): left to the invitations file;
#   - the "roadblocks smashed x of 2" progress notice (outlaw02 graph, client-side gate #46):
#     not decoded;
#   - what decides whether the completion comes before, with or after the outcome's frame;
#   - whose objective a pursuit completes when several players are in the session: not observed;
#   - the pursuit objectives of Outlaw 03 to 05: their graphs are not read;
#   - the waits between the objectives, the Outlaw 02 time trial and drift trial and the video
#     missions belong to the story objectives and event files.
