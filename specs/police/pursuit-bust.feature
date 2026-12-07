# Status: DRAFT (not approved)
#
# Sources named in the evidence comments (all in the private research workspace):
#   "spec note" = research note "Pursuit specification - 2026-12-03" (section numbers given);
#   "bust trace" = the recorded result of the police-r6 trace "bust-outlaw02" (busting membership,
#   meter, bust rows, bank), which spec note 11.16 builds on;
#   client addresses are virtual addresses in the game client image;
#   EBX = installed game content; captures are named by their research names (MRO ep2, MRO ep3,
#   drag ep3, drag ep4); times are capture clock seconds unless given as "+" seconds from the bust;
#   rows are capture row numbers.
# TRACED in this file means the spec note or the bust trace records the behaviour as traced in the
# client; the draft's author read those records, not the disassembly.
# Official row times are the client capture's times. In the bust trace's replay of the official
# motion they come 0.07 to 0.14 s after the host's decision, so a row time is evidence for a host
# time, never the host time itself.

Feature: Police pursuit - getting busted
  While a chase is live, the host keeps a "busting meter" from 0 to 1. It fills while the racer
  stands (almost) still next to a chasing cop that also stands still, faster with more such cops,
  and drains when the racer gets away. A racer who lets the meter pass half and then gets away is
  fined for resisting arrest. A full meter ends the pursuit as busted: the racer's car is held,
  the busted result is shown in three phases over 12 s, and the fine is taken from the bank, at
  most what the bank holds.

  Background:
    Given a pursuit of one racer
    And these installed values: bust time 4.0 s (BustTime), bust escape time 2.0 s (BustEscapeTime), slow-down speeds 10 mph and 20 mph (BustMinTargetSpeed, BustMaxTargetSpeed), bonus per extra cop 0.2 (BustingMultipleCopBonus), resisting threshold 0.5 (BustingResistingArrestThreshold), result phases 6.0 s and 6.0 s (TimeInSummary, TimeInFine)
    And "the host frame" is one run of the game mode's update with its frame time dt
    And "a chasing cop" is a cop on the pursuit's list of chasing cops (CopMap)
    And "a busting cop" is a chasing cop the host counts as busting the racer
    And "the meter" is the busting meter, a number from 0 to 1
    And speeds are in miles per hour (1 mph = 0.44704 m/s) and distances are from the racer to the cop

  # ----------------------------------------------------------------------------------------------
  # Which cops are busting (the membership test)
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: membership test 0x14466c030, normal path with 0x144607120 returning false: a cop
  #   is added when the
  #   racer's speed is at most 5 mph, the cop's speed is at most 5 mph and the distance is at most
  #   15 m (squared comparisons, "<="). Bust trace (busting meter item); spec note 11.16.
  @PUR-BST-MBR-001
  Scenario Outline: A stopped chasing cop within 15 m of a stopped racer starts busting
    Given a chasing cop that is not busting
    And the racer's speed is <racer> mph, the cop's speed is <cop> mph and the cop is <distance> m away
    And the pursuit is active and the roadblock alternative does not apply
    And the host's additional cop eligibility check permits this cop
    When a host frame runs
    Then the cop is a busting cop

    Examples:
      | racer | cop | distance |
      | 0.0   | 0.0 | 3.0      |
      | 1.6   | 3.0 | 2.5      |
      | 5.0   | 5.0 | 15.0     |

  # Evidence [TRACED]: as PUR-BST-MBR-001: with the additional cop check permitting and no roadblock override, each condition is needed. Bust trace;
  #   spec note 11.16.
  @PUR-BST-MBR-002
  Scenario Outline: A cop does not start busting when <what>
    Given a chasing cop that is not busting
    And the racer's speed is <racer> mph, the cop's speed is <cop> mph and the cop is <distance> m away
    And the pursuit is active and the roadblock alternative does not apply
    And the host's additional cop eligibility check permits this cop
    When a host frame runs
    Then the cop is not a busting cop

    Examples:
      | what                      | racer | cop | distance |
      | the racer is above 5 mph  | 5.1   | 0.0 | 3.0      |
      | the cop is above 5 mph    | 0.0   | 5.1 | 3.0      |
      | the cop is beyond 15 m    | 0.0   | 0.0 | 15.1     |

  # Evidence [TRACED]: on the normal path with the cop still eligible, 0x14466c030 removes a busting cop when the racer's speed or the cop's
  #   speed is at least 20 mph or the distance is at least 20 m (">="); between the two sets of
  #   limits a busting cop stays one. Bust trace; spec note 11.16.
  @PUR-BST-MBR-003
  Scenario: A busting cop keeps busting between the starting and the stopping limits
    Given a busting cop
    And the racer's speed is 12.0 mph, the cop's speed is 10.0 mph and the cop is 18.0 m away
    And the pursuit is active and the roadblock alternative does not apply
    And the host's additional cop eligibility check permits this cop
    When a host frame runs
    Then the cop is still a busting cop

  # Evidence [TRACED, OBSERVED]: TRACED - as PUR-BST-MBR-003, the three removal conditions.
  #   OBSERVED - drag ep3's first busting window ends without a bust as the racer drives off
  #   (started row 65027 at 1273.284, ended row 65081 at 1274.384); the bust trace's replay of the
  #   official motion with these limits gives 1273.200 and 1274.300. Bust trace; spec note 11.16.
  @PUR-BST-MBR-004
  Scenario Outline: A busting cop stops busting when <what>
    Given a busting cop
    And the racer's speed is <racer> mph, the cop's speed is <cop> mph and the cop is <distance> m away
    And the pursuit is active and the roadblock alternative does not apply
    And the host's additional cop eligibility check permits this cop
    When a host frame runs
    Then the cop is not a busting cop

    Examples:
      | what                     | racer | cop  | distance |
      | the racer reaches 20 mph | 20.0  | 0.0  | 3.0      |
      | the cop reaches 20 mph   | 0.0   | 20.0 | 3.0      |
      | the cop is 20 m away     | 0.0   | 0.0  | 20.0     |

  # Evidence [TRACED, OBSERVED]: TRACED - the membership test runs per chasing cop (spec note 11.16).
  #   OBSERVED - drag ep4: cop 175 was never on the CopMap; replaying the traced rule on the official
  #   motion with that cop counted gives a ResistedArrest at +320.7 s that the official episode does
  #   not have, and with the CopMap's cops only it gives none, as officially. Spec note 11.41.
  @PUR-BST-MBR-005
  Scenario: A cop that is not chasing the racer never busts
    Given a cop that is not on the list of chasing cops stands still 2.0 m from the racer
    And the racer's speed is 0.0 mph and the meter is 0
    When the host runs its frames for 6.0 s
    Then no busting starts
    And the meter is 0

  # Evidence [TRACED]: the mode's update 0x14466af70 calls the membership update (0x14466be90, at
  #   0x14466b143) and the meter update (0x14466bb10, at 0x14466b151) only in the mode's active
  #   state (+0x37c is 4, tested at 0x14466b014); before that it runs the pull-over prompt instead.
  #   Spec note 11.53 item 1.
  @PUR-BST-MBR-006
  Scenario: There is no busting before the chase is live
    Given the pursuit is spotted but not yet active
    And a chasing cop stands still 2.0 m from the racer, the racer's speed is 0.0 mph and the meter is 0
    When the host runs its frames for 6.0 s
    Then no busting starts
    And the meter is 0

  # ----------------------------------------------------------------------------------------------
  # The meter
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - meter update 0x14466bb10: with n busting cops and the
  #   racer at v mph the meter rises by (1 - clamp((v - 10) / 10, 0, 1)) x 0.25 x (1 + 0.2 (n - 1))
  #   per second. OBSERVED - MRO ep2: the mode's meter value rises 0.0250 per 0.1 s row from
  #   604.951 to exactly 1.0 at 608.949 (0.25 per second, one cop); MRO ep3: the slope changes to
  #   0.30 per second at 2669.668, when a second cop is busting. Bust trace; spec note 9, 11.16.
  @PUR-BST-MTR-001
  Scenario Outline: The meter fills by the racer's speed and the number of busting cops
    Given <cops> busting cops
    And the racer's speed is <speed> mph
    When a host frame of dt runs
    Then the meter rises by <rate> x dt

    Examples:
      | cops | speed | rate  |
      | 1    | 0.0   | 0.25  |
      | 1    | 10.0  | 0.25  |
      | 1    | 15.0  | 0.125 |
      | 1    | 19.0  | 0.025 |
      | 2    | 0.0   | 0.30  |
      | 2    | 15.0  | 0.15  |
      | 3    | 0.0   | 0.35  |

  # Evidence [TRACED, OBSERVED]: TRACED - 0x14466bb10: with no busting cop the meter falls by 0.5
  #   per second and is kept within 0 and 1. OBSERVED - the official meter values fall at exactly
  #   0.5 per second (the bust trace's check of the mode's meter value in MRO ep3 and drag ep3).
  #   Bust trace; spec note 11.16.
  @PUR-BST-MTR-002
  Scenario Outline: With no busting cop the meter drains by 0.5 per second down to zero
    Given no cop is busting and the meter is <before>
    When one update of 0.1 s runs
    Then the meter is <after>

    Examples:
      | before | after |
      | 0.50   | 0.45  |
      | 0.01   | 0.00  |

  # Evidence [TRACED, INFERRED]: TRACED - the mode's update 0x14466af70 calls the meter update once
  #   per run with the UpdateInfo's first float as dt (movss xmm1,[r12] at 0x14466b148), the same dt
  #   and the same run as the hidden-time update, after it and after the cooldown start of that run.
  #   INFERRED - that this update runs on the host's 1/30 s update walks with dt = 1/30 s (the pass
  #   that runs it is not traced; the official meter steps at 30 Hz, first row 0.0167). Spec note
  #   11.51, 11.53 items 1-3.
  @PUR-BST-MTR-003
  Scenario: The meter accumulates the duration supplied to each mode update
    Given one busting cop, a stopped racer and an empty meter
    When the mode receives two successive updates with durations a and b seconds, with a + b below 4.0 s
    Then the meter after the second update is 0.25 times (a + b)

  # Evidence [TRACED, OBSERVED]: TRACED - the first cop added by the membership test starts the
  #   busting (0x14466c251) and the host fires the "busting started" event. OBSERVED - mode entity 1
  #   event [16] in the row the meter starts to rise: MRO ep2 604.951; drag ep3 1273.284 (row
  #   65027) and 1281.485 (row 65449); MRO ep3 2509.068, 2553.469, 2668.668 (row 138344), 2718.369
  #   and 2720.270. Bust trace; spec note 1.10, 11.16.
  @PUR-BST-MTR-004
  Scenario: The first busting cop starts the busting
    Given no cop is busting and the meter is 0
    When a host frame makes a chasing cop a busting cop
    Then the host tells the client, in that frame, that busting started (the mode's event 16)

  # Evidence [OBSERVED]: MRO ep3's busting from 2668.668 to 2672.668: a second cop is busting
  #   from 2669.668 (the slope change) and the stretch has one event [16] (2668.668) and one [17]
  #   (2672.668); the episode's ten such events are five starts and five ends. Bust trace.
  @PUR-BST-MTR-005
  Scenario: A second busting cop does not start the busting again
    Given one busting cop and the meter is 0.25
    When a host frame makes a second chasing cop a busting cop
    Then the host does not tell the client again that busting started

  # Evidence [TRACED, OBSERVED]: TRACED - 0x14466bb10: when the meter falls from above 0 to 0 the
  #   host fires the "busting ended" event. OBSERVED - mode entity 1 event [17] in the row the meter
  #   value reaches 0: drag ep3 1274.384 (row 65081); MRO ep3 2510.969, 2555.468, 2672.668 (row
  #   138555), 2719.868 and 2722.272. Bust trace; spec note 11.16, 11.41.
  @PUR-BST-MTR-006
  Scenario: The busting ends in the frame the meter is back at zero
    Given no cop is busting and the meter is 0.01
    When a host frame of 1/30 s runs
    Then the host tells the client, in that frame, that busting ended (the mode's event 17)

  # ----------------------------------------------------------------------------------------------
  # Resisting arrest
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - 0x14466bb10 sets a flag (+0x301, at 0x14466bd0d) while a
  #   cop is busting and the meter is above the resisting threshold (+0x58, 0.5); when the meter
  #   falls from above 0 to 0 with the flag set it reports ResistedArrest (action 1) through the
  #   racer's fine limiter (0x1446305c0 at 0x14466bd8a) and then fires event 0x606620cc (0x14466bda0).
  #   OBSERVED - MRO ep3 row 138555 (2672.668) carries the meter's 0, entity 1 [17], the fine
  #   (action 1, +550: observed amount; the base is 500) and entity 2 [36]; the meter's peak
  #   before it is 0.7023. The handler emits the end event at 0x14466bd4a before the offence
  #   report at 0x14466bd8a and the subsequent event at 0x14466bda0. Spec note 1.3, 1.5, 11.41; bust trace.
  @PUR-BST-RES-001
  Scenario: Emptying a bust meter that passed half reports ResistedArrest
    Given the meter exceeded 0.5 with a cop busting and every cop has since stopped busting
    When the meter drains to 0
    Then the host reports the racer's ResistedArrest offence after the busting-ended event and before the subsequent mode event 36

  # Evidence [TRACED, OBSERVED]: TRACED - the flag of PUR-BST-RES-001 is set only while busting
  #   with the meter above 0.5 (strict comparison at 0x14466bcfd). OBSERVED - no ResistedArrest fine and no second event [36] in the
  #   other busting stretches that ended without a bust, each too short for the meter to pass 0.5:
  #   drag ep3 1273.284 to 1274.384 (1.1 s) and MRO ep3's other four (1.5 to 2.0 s from start to
  #   end); replaying the traced rule on the official motion gives MRO ep3's one fine and none in
  #   MRO ep2, drag ep2, ep3, ep4, E1026 ep3 and ep4. Bust trace; spec note 11.41.
  @PUR-BST-RES-002
  Scenario: A racer who gets away before the meter passed half is not fined
    Given one busting cop and the meter has risen to 0.40
    And the busting cop stops busting and no other cop is busting
    When a host frame brings the meter back to 0
    Then the host tells the client that busting ended (the mode's event 17)
    And no ResistedArrest offence is put to the fine limiter
    And the mode's second part's event 36 is not sent

  # Evidence [TRACED]: the event 0x606620cc is fired after the ResistedArrest report whatever the
  #   limiter answered ("unconditionally", 0x14466bda0). Spec note 11.41. No official row shows a
  #   refused ResistedArrest.
  @PUR-BST-RES-003
  Scenario: Event 36 follows a resisted arrest even when the fine limiter refuses the fine
    Given the meter passed 0.5 while a cop was busting, and no cop is busting now
    And the racer's fine limiter refuses a ResistedArrest fine at this time
    When a host frame brings the meter back to 0
    Then no ResistedArrest fine is charged
    And the host sends the mode's second part's event 36 in that frame

  # Evidence [TRACED]: TRACED - only a busting start clears the flag (the write of
  #   word [+0x300] = 1 at 0x14466c251, in the membership test); nothing else does, not the
  #   draining and not the "busting ended" event. Spec note 11.41. Removing the last cop clears +0x300 at
  #   0x14466c2e7. Adding the first again takes the start path at 0x14466c284. No official episode has a start while the meter drains.
  @PUR-BST-RES-004
  Scenario: A new busting start forgets that the meter had passed half
    Given the meter passed 0.5 while a cop was busting, and has drained to 0.20 with no cop busting
    When a chasing cop starts busting, the meter rises to 0.30, the cop stops busting and the meter drains to 0
    Then no ResistedArrest offence is put to the fine limiter
    And the mode's second part's event 36 is not sent

  # ----------------------------------------------------------------------------------------------
  # The bust
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - 0x14466bb10: 0x14466bc9c–0x14466bcb0 clamps the meter to [0,1] before the full-meter bust test. OBSERVED - the
  #   mode's meter value is exactly 1.0 in the row of outcome code 1 (LOGIC entity 5 [1]): MRO ep2
  #   row 30927 (608.949); drag ep3's bust is row 65648 (1285.486). Bust trace; spec note 1.10, 9.
  @PUR-BST-OUT-001
  Scenario: A full meter busts the racer
    Given one busting cop and the racer's speed is 0.0 mph
    When a host frame brings the meter to 1.0
    Then the pursuit ends as busted in that frame (outcome code 1)

  # Evidence [TRACED, OBSERVED]: TRACED - PUR-BST-MTR-001 at 0.25 per second from 0. OBSERVED - from
  #   the busting-started row to the code-1 row: MRO ep2 604.951 -> 608.949 (3.998 s); drag ep3
  #   1281.485 -> 1285.486 (4.001 s). The bust trace's replay of the official motion puts the host's
  #   start and bust at 604.833 and 608.833 (MRO ep2) and at 1281.367 and 1285.367 (drag ep3).
  @PUR-BST-OUT-002
  Scenario: One cop busts a stopped racer 4.0 s after the busting started
    Given the meter is 0
    And a chasing cop stands still 2.5 m from the racer and the racer's speed stays at or below 5 mph
    When the busting starts and the host runs its frames
    Then the racer is busted 4.0 s after the busting started

  # Evidence [OBSERVED]: the bust's rows. MRO ep2 row 30927: LOGIC entity 5 [1], each participant's
  #   list calls `1 m1` (leave the escape list) and `15 m0` (enter the busted state's list), and
  #   entity 2 [22]; drag ep3 row 65648 the same with the roadblockcollisionplb (4606) deleted in
  #   that row (spec note 1.10 records the collision object lifetime); entity 2 [22] in row 65652 (0.099 s later). What event 22 means is not traced.
  #   Bust trace (bust row recipes); spec note 1.10, 11.51.
  @PUR-BST-OUT-003
  Scenario: A bust moves the racer and cop into the busted list
    Given a pursuit of racer 377 chased by cop 1694
    When the racer is busted
    Then the client receives outcome code 1 and both participants leave the escape list and enter the busted list in its row

  # Evidence [OBSERVED]: drag ep3 row 65648 deletes roadblockcollisionplb 4606 in the code-1 update.
  #   Spec note 1.10 records the collision object's lifetime ending in the bust row.
  @PUR-BST-OUT-006
  Scenario: The bust update removes the pursuit's roadblock collision object
    Given the pursuit's roadblock collision object exists
    When the client receives the busted outcome
    Then the collision object is deleted in that update

  # Evidence [OBSERVED]: MRO ep2 row 30927 creates the racer's ScriptedInputGoal 3090 (handbrake
  #   1.0, every other input 0), sets the racer's Actor 402 to name it (flag_a true, refs [3090]),
  #   deletes the racer's standing goals (2301, 2302), and creates the busted state's input lock
  #   3091 (gameplay/lockvehicleinputparticipantlogic on the mode, for participant 377); drag ep3
  #   row 65648 the same (goal 5259, lock 5257, the racer's Wander 5069 deleted). EBX
  #   bustedgamemodestateprefab #2, #3, #7, #10. Bust trace; spec note 1.10, 11.27.
  @PUR-BST-OUT-004
  Scenario: A busted racer's car is held
    When the racer is busted
    Then in that frame the racer's car is given one driving order: handbrake fully on, throttle, steering and brake at 0
    And the racer's earlier driving orders are removed
    And an input lock for the racer is created on the pursuit mode in that frame

  # Evidence [OBSERVED]: MRO ep2 row 30927 creates the cop's ScriptedInputGoal 3093 (handbrake 1.0,
  #   every other input 0), sets cop Actor 1695 to refs [3093] and deletes its chase pair (2925,
  #   2930); drag ep3 row 65648 the same (goal 5260, chase pair 5070/5071 deleted). Each official
  #   bust has one chasing cop. Bust trace; spec note 11.11.
  @PUR-BST-OUT-005
  Scenario: The cop that busted the racer stops too
    Given the racer is chased by one cop
    When the racer is busted
    Then in that frame the cop's chase orders are removed
    And the cop's car is given one driving order: handbrake fully on, throttle, steering and brake at 0

  # ----------------------------------------------------------------------------------------------
  # The busted result and the fine
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED]: the bust row creates gameplay/tests/bustedtestsequence for the pursued
  #   participant with PursuitResult words [bank balance before the withdrawal, total fine] and
  #   tag 1: MRO ep2 row 30927 [104732, 1200] (1200 = creation snapshot 500 + fine calls 700);
  #   drag ep3 row 65648 [86244, 2640]. In row 30927 the outcome's event goes before the
  #   sequence's creation. Bust trace; spec note 1.10, 11.24, 11.26.
  @PUR-BST-SEQ-001
  Scenario Outline: The busted result starts in the bust's frame with the balance and the fine
    Given the racer's bank balance is <balance> and the pursuit's fine total is <fine>
    When the racer is busted
    Then the host creates the busted result for the racer in that frame, after it told the outcome
    And the result carries the balance <balance>, the fine <fine> and phase 1 (PursuitResult tag 1)

    Examples:
      | balance | fine |
      | 104732  | 1200 |
      | 86244   | 2640 |

  # Evidence [OBSERVED, TRACED]: OBSERVED - the result's tag goes to 2 and then to 4 with no other
  #   value changed: MRO ep2 rows 31246 (+6.004 s) and 31558 (+11.999 s); drag ep3 rows 65949 and
  #   66253 (+11.999 s). TRACED (content) - EBX bustedtestsequence #20 PursuitResultController
  #   TimeInSummary 6.0 and TimeInFine 6.0. Tag 3 (TimeInDebt 6.0) is in no capture. Bust trace;
  #   spec note 1.10, 11.24.
  @PUR-BST-SEQ-002
  Scenario Outline: The busted result steps to its next phase every 6.0 s
    Given the racer was busted and the busted result started in phase 1
    When <seconds> s have passed since the bust
    Then the result is in phase <phase> (PursuitResult tag <phase>)
    And its balance and its fine are unchanged

    Examples:
      | seconds | phase |
      | 6.0     | 2     |
      | 12.0    | 4     |

  # Evidence [OBSERVED, TRACED]: OBSERVED - MRO ep2 row 31558 (+11.999 s): tag 4, the host's Stop of
  #   the sequence (its call `0 m0`), the cop's handbrake goal 3093 deleted (Actor 1695 refs []),
  #   and the cop's list calls `15 m1`, `14 m0`, `0 m3`, `46 m1` with the cop count 0. Drag ep3:
  #   tag 4 and the goal's deletion (5260) in row 66253 (+11.999 s); the cop's list calls come with
  #   the Stop in row 66264 before the end row 66269. The time of row 66264 is unresolved. TRACED (content) - the
  #   controller's event after TimeInFine goes to the sequence's Stop, which is the host's to send
  #   (EBX bustedtestsequence #20 -> #1). Bust trace; spec note 11.24, 11.51.
  @PUR-BST-SEQ-003
  Scenario: The cop leaves the chase when the busted result sequence stops
    Given racer 377 was busted by cop 1694 in MRO ep2
    When the result reaches phase 4 and its stop is sent in row 31558
    Then the cop moves from the busted list to the final list
    And the cop leaves the pursuit and its visibility target is removed, with zero chasing cops reported

  # Evidence [OBSERVED]: the released cop takes Wander and LookForLawbreakers goals: MRO ep2 row
  #   31563 (+12.098 s, goals 3161 and 3162, 0.099 s after its handbrake goal went); drag ep3 row
  #   66253 (goals 5341 and 5342, in the row that deletes its handbrake goal). Bust trace; spec
  #   note 11.11.
  @PUR-BST-SEQ-004
  Scenario: The released cop goes back on patrol
    Given the cop's handbrake order was removed 12.0 s after the bust
    When at most 0.1 s have passed
    Then the cop has the two patrol orders: wander, and look for lawbreakers

  # Evidence [OBSERVED]: MRO ep2 row 31558 and drag ep3 row 66253 both delete the cop's
  #   scripted handbrake goal in phase 4's row. Spec note 11.24 and 11.51.
  @PUR-BST-SEQ-005
  Scenario: Phase 4 releases the busting cop's handbrake
    Given the busting cop is held by the busted result sequence
    When the result switches to phase 4
    Then the cop's handbrake order is removed in the same captured update

  # Evidence [TRACED, OBSERVED]: TRACED (content) - gameplay/cops/pursuitscoring_busted: the bank
  #   balance query, a compare and an int hub feed one Withdraw of min(Fine, Balance). OBSERVED -
  #   MRO ep2: 104732 -> 103532 for the fine 1200; drag ep3: 86244 -> 83604 for 2640. Bust trace
  #   (withdrawal item); spec note 1.10, 11.19.
  @PUR-BST-BNK-001
  Scenario Outline: A bust takes the pursuit's fine from the racer's bank
    Given the racer's bank balance is <before> and the pursuit's fine total is <fine>
    When the racer is busted
    Then the racer's bank balance is <after>

    Examples:
      | before | fine | after  |
      | 104732 | 1200 | 103532 |
      | 86244  | 2640 | 83604  |

  # Evidence [TRACED]: the min(Fine, Balance) branch of pursuitscoring_busted (content graph, as
  #   PUR-BST-BNK-001). No capture has a balance below the fine, so this is never seen on the wire.
  #   Bust trace (open item); spec note 1.10.
  @PUR-BST-BNK-002
  Scenario: A racer who cannot pay the whole fine pays what the bank holds
    Given the racer's bank balance is 120 and the pursuit's fine total is 1200
    When the racer is busted
    Then 120 is taken from the bank
    And the racer's bank balance is 0

  # Evidence [OBSERVED]: the new balance goes to the client twice (BankEntity updateBalance), in
  #   the outcome's row or 0.1 to 0.2 s after it: MRO ep2 twice in row 30933 (0.1 s after row
  #   30927), drag ep3 once in row 65648 and once in row 65652 (0.099 s later). Which frame the
  #   host chooses is not traced. Bust trace (withdrawal items).
  @PUR-BST-BNK-003
  Scenario: The new balance is told to the client twice, right after the bust
    Given the racer's bank balance is 104732 and the pursuit's fine total is 1200
    When the racer is busted
    Then the host tells the client the new balance 103532 two times
    And both go out no earlier than the bust's frame and no later than 0.2 s after it

  # ----------------------------------------------------------------------------------------------
  # The end of a busted pursuit
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED, INFERRED]: OBSERVED - the end row comes after the client reports the
  #   stopped sequence complete (its call `0 m1`): MRO ep2 completion +12.041 s, row 31569 at
  #   +12.198 s; drag ep3 row 66269 at +12.302 s. The row clears the racer's Actor (flag_a false),
  #   deletes the illegalactivityplb, the racer's handbrake goal, the input lock and the sequence
  #   (MRO 2921, 3090, 3091, 3092; drag lists five deletions, not all identified) and moves the racer out
  #   of the busted list (`15 m1`, `14 m0`, `0 m1`). INFERRED - that the completion is what brings
  #   the end row (2 of 2 busts; the sequence manager reaps a sequence at its end state, 0x1445db890,
  #   but the step from the client's completion to that state is not traced). Bust trace; spec note
  #   11.24, 11.27, 11.51.
  @PUR-BST-END-001
  Scenario: The racer is released when the game reports the busted result finished
    Given the host stopped the busted result 12.0 s after the bust
    When the client reports that the busted result is complete
    Then the host removes the racer's handbrake order and the input lock
    And it deletes the busted result and the racer's offence tracker (illegalactivityplb)
    And it tells the client that the racer moved from the busted list to the final list

  # Evidence [OBSERVED]: MRO ep2 row 31569: Chase 0 with no visibility target,
  #   mode call 0 m7, and 0 m1 closing the mode. No racer 0 m3 occurs here (11.24, 11.51).
  @PUR-BST-END-003
  Scenario: Releasing the MRO racer clears the chase and its target
    Given the host has received the result-sequence completion for the MRO ep2 bust
    When it releases the racer in the chase-end update
    Then the chase value is zero and there is no visibility target
    And the mode sends its method 7 in that update

  # Evidence [OBSERVED]: the mode is deleted after the end row, 12.4 s (MRO ep2 row 31583, +12.399 s)
  #   and 12.6 s (drag ep3 row 66286, +12.613 s) after the bust; MRO ep2’s end-row method 7 precedes the client’s method 0 call.
  #   In nine decoded pursuits the deletion follows the client call by 0.15 to 0.18 s (11.2).
  #   Spec note 1.10; bust trace.
  @PUR-BST-END-002
  Scenario: The captured busted mode disappears after the client asks for its deletion
    Given the racer has been released after the MRO ep2 bust
    When the client sends its leave call at 41.744 s after pursuit creation
    Then the next mode deletion is recorded at 41.897 s, 0.153 s after that call

# Not specified here, for want of exact evidence (spec note 1.10, 7, 11.16, 11.41, 11.51, 11.53;
# bust trace, open items):
#   - what condition causes the extra cop eligibility check 0x144607120 to refuse the cop:
#     the add and keep paths both read its result (0x14466c1cc, 0x14466c2c9);
#   - busting next to a roadblock: the membership test has a "near a roadblock" alternative to the
#     stopped cop within 15 m (a traced branch); what counts as near is not traced and no official
#     busting window exercises it;
#   - whether the meter runs during a cooldown, and what becomes of a busting cop that the host
#     drops from the chase or that loses its car: not traced, not observed;
#   - the meaning of the additional event at 0x14466bcf0 when the meter crosses above the
#     threshold at data +0x88: the call is traced; the visible effect is unknown;
#   - what the loudhailer 2 m0 and vehicle 9 m3 in the two bust rows do for the player;
#   - which cops are halted and released when more than one cop chases at the bust: each official
#     bust has one;
#   - the result's debt phase (PursuitResult tag 3, TimeInDebt 6.0) and the result's values when the
#     balance is below the fine: never observed;
#   - what phase 4 of the result shows (debt or end): untraced;
#   - the frame in which the two balance updates go out, and how the withdrawal reaches the saved
#     profile: not traced;
#   - the return to the garage seen in the row that deletes the mode in both official busts (MRO
#     ep2 row 31583, drag ep3 row 66286), and the racer's earlier driving orders coming back at the
#     release (MRO ep2 only): what starts them is not traced;
#   - what a bust does to an event the racer is in (MRO ep2's bust was inside a time trial; a bust
#     inside the Outlaw time trial is in no capture);
#   - what the mode's second part's events 22 and 36 mean to the game: observed only;
#   - the meter's value sent to the game every frame (the gauge), the phone message sent in the
#     bust's row, the result's score rows and "no REP for a bust" belong to other features (pursuit
#     HUD, Outlaw objectives, pursuit results) and are not specified here.
