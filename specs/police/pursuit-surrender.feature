# Status: DRAFT (not approved)
#
# Sources named in the evidence comments (all in the private research workspace):
#   "spec note" = research note "Pursuit specification - 2026-12-03" (section numbers given);
#   client addresses are in the game client image (RVA = file offset + 0x140000000);
#   EBX = installed game content; captures are named by their research names. The three official
#   surrenders are E1026 ep2 (mode 1692, created at capture time 299.093), E1026 ep4 (mode 3059,
#   created 580.398) and drag ep1 (mode 2091, created 789.482); times are capture clock seconds
#   unless given as "+" seconds from the pursuit's creation; rows are capture row numbers.
# TRACED in this file means one of two things, and each comment says which: the spec note records
# the behaviour as traced in the client, or the draft's author read it in the research workspace's
# saved disassembly or content dump ("read for this draft"). Nothing was disassembled anew.
# Official row times are the client capture's times, not the host's.
# Owned by other files and not repeated here: when the pull-over prompt opens and when a pursuit
# goes live (pull-over and activation), the result a surrendered pursuit reports, its missing REP
# and its story messages (pursuit results, outlaw objectives), fine amounts (pursuit fines).

Feature: Police pursuit - surrendering
  At the start of a low-heat pursuit the racer is offered to pull over. When the game client asks
  to surrender, the host ends the pursuit as surrendered: the cops stand down, the pursuit's whole
  fine leaves the racer's bank, and about a second later the pursuit is closed and deleted.

  Background:
    Given a pursuit of one racer chased by one cop
    And these installed values: surrender heat threshold 1 (SurrenderHeatLevelThreshold), surrendered delay 1.0 s (the surrendered state's Delay)
    And "the surrender request" is the client's message on the pursuit asking to surrender
    And "live" means the pursuit has been activated (the chase has begun)
    And "the host frame" is one run of the game mode's update

  # ----------------------------------------------------------------------------------------------
  # The surrender request
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED, read for this draft - EBX escapegamemodestateprefab: the
  #   EventSync #22 feeds the escape state's server input 0xf8a7a85b; its handler 0x1446638a0 does
  #   nothing when the mode's state (+0x37c) is 4 (live), else sets the state to 2. TRACED, spec note
  #   11.53 items 1 and 8 - in state 2 the mode's update 0x14466af70 (0x14466b040) fires the
  #   surrender output 0x3837d22b (943182379) for the racer. OBSERVED - the client's LOGIC on the
  #   mode (entity 2, event 3762967) is followed by outcome code 2 in all three official
  #   surrenders: E1026 ep2 301.654 row 15436 -> 301.793 row 15443 (fine 115, heat 1); E1026 ep4
  #   582.516 row 30165 -> 582.695 row 30173 (fine 50, heat 0); drag ep1 792.699 row 39820 ->
  #   792.979 row 39836 (fine 50, heat 0). Spec note 1.2, 11.2.
  @PUR-SUR-REQ-001
  Scenario Outline: A surrender request ends a pursuit that is not live as surrendered
    Given the pursuit is not live
    And its fine total is <fine>, which is heat <heat>
    When the client sends the surrender request
    Then the host tells the client that the pursuit ended as surrendered (outcome code 2)

    Examples:
      | fine | heat |
      | 50   | 0    |
      | 115  | 1    |

  # Evidence [TRACED]: read for this draft - the handler 0x1446638a0 returns at once when the
  #   mode's state is 4 (cmp dword [rcx+0x37c], 4; je, 0x1446638b5-0x1446638bc). No official
  #   request comes after an activation (spec note 1.2: code 2 only in pursuits without activation).
  @PUR-SUR-REQ-002
  Scenario: A surrender request on a live pursuit changes nothing
    Given the pursuit is live
    When the client sends the surrender request
    Then the pursuit does not end
    And the pursuit is still live
    And nothing is sent to the client for the request

  # Evidence [INFERRED]: from two traced facts - a pursuit above the surrender heat threshold is
  #   live at once (BustingEnabled = heat > SurrenderHeatLevelThreshold, 0x14466b42c; spec note
  #   11.12), and a live pursuit takes no surrender (PUR-SUR-REQ-002). The handler itself reads no
  #   heat. No official request comes above heat 1.
  @PUR-SUR-REQ-003
  Scenario: A pursuit above heat 1 cannot be surrendered
    Given the pursuit's fine total has reached 500, which is heat 2, so the pursuit is live
    When the client sends the surrender request
    Then the pursuit does not end
    And the pursuit is still live

  # Evidence [TRACED]: read for this draft - the handler 0x1446638a0 tests only the event and
  #   "state is not 4"; it does not test that the prompt is open (state 1) and reads no speed.
  #   Never observed: in all three official surrenders the prompt was open (it opened at +1.096 in
  #   E1026 ep4 and +2.798 in drag ep1). What makes the client send the request is not traced.
  @PUR-SUR-REQ-004
  Scenario: A surrender request is taken even if the pull-over prompt has not opened yet
    Given the pursuit is not live
    And the pull-over prompt has not opened
    When the client sends the surrender request
    Then the host tells the client that the pursuit ended as surrendered (outcome code 2)

  # Evidence [TRACED, OBSERVED]: TRACED - the handler sets state 2 when the request is handled
  #   (0x1446638d9, read for this draft) and the mode's update fires the surrender output
  #   whenever it finds state 2 (0x14466b040; spec note 11.53 item 8); no timer or other test
  #   lies between them. OBSERVED - the official surrender rows come 0.139 s (E1026 ep2), 0.179 s
  #   (E1026 ep4) and 0.182 s (drag ep1, row 39829 at 792.881) after the client's request. When
  #   in a frame the host handles a client's request is not traced.
  @PUR-SUR-REQ-005
  Scenario: The surrender takes effect in the first host frame after the request is handled
    Given the pursuit is not live
    When the host has handled the client's surrender request
    Then the pursuit ends as surrendered in the first host frame that runs after that

  # Evidence [OBSERVED, INFERRED]: OBSERVED - outcome code 2 occurs in 3 of the 34 decoded
  #   episodes, each after the client's request; no episode has a code 2 without it, and no
  #   code-1 or code-3 episode has the request (spec note 1.2, 1.11). In E1026 ep4 the racer was
  #   still rolling at about 1.4 m/s when the client asked. INFERRED - that the host has no rule
  #   of its own: the saved disassembly read for this draft holds one instruction that sets the
  #   surrendered state (0x1446638d9, in the request handler), but not all of the client was read.
  @PUR-SUR-REQ-006
  Scenario: The host never ends a pursuit as surrendered on its own
    Given the pursuit is not live and the pull-over prompt is open
    And the racer stands still
    And the client sends no surrender request
    When the host runs its frames for 4.0 s
    Then the pursuit has not ended as surrendered

  # ----------------------------------------------------------------------------------------------
  # What the client is told at the surrender
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED, TRACED]: OBSERVED - E1026 ep4 (+2.297, one row): the prompt (mode field 9)
  #   false, CanSurrender (field 10) false, the cop 1731 and then the racer 362 each leave the
  #   escape list and enter the surrendered list (`1 m1`, `29 m0`), outcome code 2. E1026 ep2 row
  #   15443: field 9 false and the CopMap (field 50) empty. Drag ep1 row 39829 (792.881): fields 9
  #   and 10 false and the CopMap empty; its code is one row later (792.979 row 39836). Spec note
  #   11.51.
  #   TRACED, read for this draft - the handler 0x1446638a0 writes false to two of the state's
  #   bool outputs (+0x310, +0x318); the update's walk fires 0xac531004 for every participant of
  #   the escape list (0x14466b0be). That the two outputs are fields 9 and 10 is INFERRED from the rows.
  @PUR-SUR-ROW-001
  Scenario: The surrender is told to the client
    Given a pursuit of racer 362 chased by cop 1731 that is not live
    And the pull-over prompt is open
    When the pursuit ends as surrendered
    Then the host tells the client that the pursuit ended as surrendered (outcome code 2)
    And that the pull-over prompt is closed
    And that surrendering is no longer possible (CanSurrender false)
    And that the list of chasing cops (CopMap) is now empty
    And that cop 1731 and racer 362 each left the escape list and entered the surrendered list

  # Evidence [TRACED, OBSERVED]: TRACED - EBX escapegamemode: the surrender output 943182379
  #   fires the fine tracker's Disable (#4b57e81e, server); the mode fires it at a surrender
  #   (0x14466b08b); while disabled, adding a fine returns at once with no fine and no heat (spec
  #   note 11.24). OBSERVED - no fine call follows the code 2 in the three official surrenders
  #   (spec note 1.2: "without activation or fine RPC").
  @PUR-SUR-ROW-002
  Scenario: No fine is charged after the surrender
    Given the pursuit ended as surrendered with a fine total of 50
    When the racer commits an offence before the pursuit is deleted
    Then no fine is charged
    And the pursuit's fine total is still 50

  # Evidence [TRACED, OBSERVED]: TRACED, read for this draft - the prompt update 0x14466cb40 runs
  #   its time caps only in states 0 and 1 (cmp eax, 1; ja, 0x14466cb64) and its speed rules only
  #   in states 0 and 1 (0x14466cba7-0x14466cbb1); the surrendered state is 2. OBSERVED - none of
  #   the three official surrenders has an activation (E1026 ep4: none in the 1.199 s to its deletion).
  @PUR-SUR-ROW-003
  Scenario: A surrendered pursuit does not go live
    Given the pursuit ended as surrendered 2.0 s after its creation
    When the racer drives off at 60 mph
    And 25.0 s have passed since the pursuit's creation
    Then the pursuit has not gone live

  # Evidence [TRACED]: read for this draft - EBX escapegamemode: the surrender output 943182379
  #   fires Stop on the mode's three stopwatches (#36, #37, #38; #37 feeds the pursuit's Time,
  #   #38 its TimeBeingChased). What the stopwatches started from is not traced (spec note 7).
  @PUR-SUR-ROW-004
  Scenario: The pursuit's clocks stop at the surrender
    Given the pursuit is not live
    When the pursuit ends as surrendered
    Then the pursuit's time and its time being chased stop growing

  # ----------------------------------------------------------------------------------------------
  # The fine leaves the bank
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED (content, spec note 11.19; graph read for this draft) -
  #   EBX gameplay/cops/pursuitscoring_surrender: the surrender output runs a server-side bank
  #   withdrawal whose amount is the fine tracker's Fine, with no balance test and no minimum.
  #   OBSERVED - the three official surrenders: E1026 ep2 31219 -> 31104 (row 15448), E1026 ep4
  #   33104 -> 33054 (row 30173), drag ep1 84294 -> 84244 (row 39846). Spec note 11.16, 11.19;
  #   drag ep1's pair is in the police-r6 round's trace note ("withdrawal on the wire").
  @PUR-SUR-BANK-001
  Scenario Outline: The pursuit's whole fine leaves the racer's bank
    Given the racer's bank balance is <before>
    And the pursuit's fine total is <fine>
    When the pursuit ends as surrendered
    Then the racer's bank balance is <after>

    Examples:
      | before | fine | after |
      | 31219  | 115  | 31104 |
      | 33104  | 50   | 33054 |
      | 84294  | 50   | 84244 |

  # Evidence [OBSERVED]: the bank's balance update is sent twice at each of the five official
  #   busts and surrenders (police-r6 round's trace note, "withdrawal on the wire"; spec note 11.19).
  #   E1026 ep4: 33054 in the surrender's row (30173) and again 0.100 s later. E1026 ep2: 31104
  #   at 301.894 (row 15448), 0.101 s after the code 2. Drag ep1: 84244 at row 39846, after the
  #   code's row 39836.
  @PUR-SUR-BANK-002
  Scenario: The new balance is sent to the client twice
    Given the racer's bank balance is 33104
    And the pursuit's fine total is 50
    When the pursuit ends as surrendered
    Then the host sends the client the new balance 33054
    And it sends the same balance 33054 a second time

  # Evidence [TRACED, OBSERVED]: TRACED (content, graph read for this draft) - the withdrawal is
  #   fired by pursuitscoring_surrender's one input event, which the surrender output fires.
  #   OBSERVED - E1026 ep4: both balance updates carry 33054, the balance less the fine once. The
  #   rows after the second update were not read for this draft.
  @PUR-SUR-BANK-003
  Scenario: The fine is taken once
    Given the racer's bank balance is 33104
    And the pursuit ended as surrendered with a fine total of 50
    When the pursuit is closed and deleted
    Then the racer's bank balance is 33054

  # ----------------------------------------------------------------------------------------------
  # The cops stand down
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED]: E1026 ep4 row 30173, the row of the code 2: the chasing cop is given a
  #   WanderGoal `[false, false, true]` and a LookForLawbreakersGoal `{0, true}`, the goals of a
  #   patrolling cop. One surrender decoded for goals. Spec note 11.10.
  @PUR-SUR-COP-001
  Scenario: The chasing cops go back to patrol at the surrender
    Given cop 1731 is chasing the racer
    When the pursuit ends as surrendered
    Then cop 1731 is given its patrol goals again: to wander and to look for lawbreakers
    And it gets them together with the outcome

  # ----------------------------------------------------------------------------------------------
  # The pursuit is closed and deleted
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED, INFERRED]: TRACED (content) - the surrender output starts
  #   surrenderedgamemodestateprefab, whose Delay of 1.0 s ends the mode (spec note 1.2).
  #   OBSERVED - the end row (Chase value 0 with no participant, TargetVisibility cleared): E1026
  #   ep4 +3.200, drag ep1 793.784 row 39877; both 0.903 s after the surrender's row and 1.082 s
  #   and 1.085 s after the client's request. INFERRED - that the 1.0 s runs from the host frame
  #   that took the request, which the surrender's row trails by about 0.1 s.
  @PUR-SUR-END-001
  Scenario: The chase is reported over 1.0 s after the surrender
    Given the pursuit ended as surrendered
    When 1.0 s have passed since the host frame in which it ended
    Then the host tells the client the chase is over: Chase with value 0 and no participant
    And that nobody is watched any more (TargetVisibility cleared)

  # Evidence [OBSERVED]: E1026 ep4 +3.298, the row after the end row (0.098 s later): the cop 1731
  #   leaves the surrendered list for the final list (`29 m1`, `14 m0`), leaves the mode
  #   (GameModeRoot method 3) and is taken off the visibility map (`46 m1`); the racer 362 leaves
  #   the surrendered list for the final list and leaves the mode; then the mode is told it ended
  #   (GameModeRoot method 1). Spec note 11.51. One surrender decoded for list calls.
  @PUR-SUR-END-002
  Scenario: After the end row every participant leaves the pursuit
    Given a pursuit of racer 362 chased by cop 1731 ended as surrendered
    When the end row has been sent
    Then the host tells the client that cop 1731 and racer 362 each left the surrendered list and entered the final list
    And that each of them left the pursuit
    And that cop 1731 is taken off the visibility map
    And that the pursuit has ended

  # Evidence [OBSERVED, INFERRED]: OBSERVED - E1026 ep4: the client's GameModeRoot call 0 method 0
  #   on the mode at +3.318, the mode deleted at +3.496. The three official deletions come 1.199 s
  #   (E1026 ep4), 1.200 s (E1026 ep2, 301.793 -> 302.993) and 1.199 s (drag ep1, 792.881 ->
  #   794.080) after the surrender's row. INFERRED - that the deletion answers the client's call:
  #   that call precedes the deletion in 9 of 9 decoded episodes of every outcome (spec note 11.2).
  #   What is deleted with the mode is specified with the escape's end (PUR-END-004).
  @PUR-SUR-END-003
  Scenario: The pursuit is deleted when the client asks, after the end row
    Given the pursuit ended as surrendered and its end row was sent
    When the client asks the host to delete the mode (GameModeRoot call 0, method 0)
    Then the host deletes the mode
    And the mode was not deleted before that call
    And the pursuit's result has gone out exactly once, as surrendered (2)

# Not specified here, for want of exact evidence (spec note 1.2, 7, 11.19, 11.51):
#   - what makes the client send the surrender request (the client's rule is not traced; in E1026
#     ep4 it came 1.022 s after the prompt opened, with the racer at about 1.4 m/s);
#   - a fine above the bank balance: the content withdraws the whole fine with no minimum, no
#     official balance was ever below a fine, and the bank's answer (a debt, the result
#     controller's TimeInDebt phase) is not traced;
#   - the timing of the two balance updates: E1026 ep4 has them in the surrender's row and 0.100 s
#     later; the others are recorded only as "in the outcome row or 0.1 to 0.2 s after it";
#   - the "FINE PAID" notification (content: shown 5 s, the fine as signed cash): whether the host
#     sends anything for it is not recorded;
#   - whether the outcome code shares a frame with the prompt and CopMap changes: it does in E1026
#     ep2 and ep4 and comes one row later in drag ep1;
#   - the order of the participants in the surrender's row: it follows the host's memory layout,
#     which no capture holds (spec note 11.51 section 2);
#   - the roadblock collision object's deletion at a surrender: the spec note records its lifetime
#     only up to the code-1 and code-3 rows;
#   - the cop loudhailer line the request handler fires (0x55f51eb4) and its last call (0x144752a30
#     on the racer): read as addresses only, their effect and wire form are not traced;
#   - a second surrender request, and a request after the racer has left the escape state (mode
#     state 3): the handler takes both, what follows is not traced;
#   - a request during a cooldown before any activation: no official pursuit cools down unactivated;
#   - the rest of the end row (the illegalactivityplb's deletion) and the cop's own leave when its
#     car goes: not recorded for a surrender;
#   - the sighting report that follows a surrender (E1026: 0.11 s before the deletion; only a plb
#     follows, no new pursuit): belongs to the pursuit trigger.
