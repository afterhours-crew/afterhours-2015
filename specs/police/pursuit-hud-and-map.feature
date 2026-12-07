# Status: DRAFT (not approved)
#
# Sources named in the evidence comments (all in the private research workspace):
#   "spec note" = research note "Pursuit specification - 2026-12-03" (section numbers given);
#   "timelines" = the decoded pursuit timelines of the official captures that the spec note's
#   sections 11.47 and 11.51 work from (drag, MRO and Manu), read row by row for this draft;
#   client addresses are in the game client image (RVA = file offset + 0x140000000);
#   EBX = installed game content (#n is a node of the named prefab); captures are named by their
#   research names (drag ep1/ep2/ep3/ep4, MRO ep2/ep3, MRO and Manu modes by their mode number);
#   times are capture clock seconds, or "+" seconds from the pursuit's creation; rows are capture
#   row numbers.
# TRACED in this file means the spec note records the behaviour as traced in the client; the
# draft's author read the note, the content and the timelines, not the disassembly.
# Official rows are about 0.1 s apart (three host frames of 1/30 s) and their times are the client
# capture's times, a network trip after the host's decision, so a row time is evidence for a host
# time, never the host time itself.
# Most of this feature is OBSERVED only: the code that writes these values is not read (spec note
# 11.51 "What remains"). Where only rows are known the scenario says what the rows show and no more.
# Who is on the map (the CopMap), the number of cops and the pursuit's heat are specified with the
# cops' joining and dropping, the cooldown and the heat; the busting meter's own rule with the bust.

Feature: Pursuit HUD and map feeds
  While a racer is pursued the host keeps the game's pursuit display fed: the busting meter, the
  cooldown's progress bar, the distance to the closest cop, the number of cops that are far away,
  and the lines the cops shout over their loudhailers.

  Background:
    Given a pursuit of one racer
    And these installed values: busting line threshold 0.6 (LoudhailerBustingThreshold), pull-over line wait 5.0 to 7.0 s (SurrenderRequestMinTime, SurrenderRequestMaxTime), threat line wait 5.0 to 15.0 s (ThreatenMinTime, ThreatenMaxTime), siren inner radius 40 m (CopAmbienceInnerRadius)
    And "the host frame" is one run of the game mode's update with its frame time of 1/30 s
    And "an update" is one batch of changes the host sends to the client
    And "live" means the chase is on for real (the pursuit is active), "waiting" means it is not live yet
    And "a loudhailer line" is one call from the host that names the pursuit and one of its cops

  # ----------------------------------------------------------------------------------------------
  # A new pursuit
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED]: the mode's creation row carries fields 2 (busting meter), 23 (cooldown
  #   progress), 25 (Spottedness) and 56 (far cops) with no value in 18 of 18 creations of the
  #   timelines (drag ep2 row 41422; 4 drag, 6 MRO, 8 Manu). Field 54 (closest cop distance) has
  #   no value in 14 of them and a value in 4, so it is left out here.
  @PUR-HUD-NEW-001
  Scenario: A new pursuit's gauges start without a value
    When a pursuit is created
    Then the creation tells the client no value for the busting meter
    And no value for the cooldown progress
    And no value for the far-cop count

  # ----------------------------------------------------------------------------------------------
  # The busting meter (the mode's field 2)
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED]: MRO ep2 rows 30713 to 30927: 41 values of field 2, one per row, from
  #   0.0167 at 604.951 to 1.0 at 608.949, each 0.025 above the last (0.25 per second, one cop).
  #   MRO ep3 rows 138344 on: 0.025, 0.05, 0.075 ... from the row of the busting start (mode
  #   entity 1 event 16) at 2668.668. Spec note 9, 11.16, 11.51.
  @PUR-HUD-MTR-001
  Scenario: The busting meter's value is told in every update while it fills
    Given the chase is live and the busting meter fills at 0.25 per second
    When three host frames (0.1 s) have run since the last update
    Then the next update tells the client the meter's value
    And that value is 0.025 above the value of the last update

  # Evidence [OBSERVED, INFERRED]: OBSERVED - the first value told is 0.0167 (MRO ep2 row 30713;
  #   MRO ep3 row 129746 at 2509.068) or 0.025 (MRO ep3 row 138344). INFERRED - these are the
  #   meter after two and three host frames of 1/30 s at 0.25 per second (0.25 / 30 = 0.00833 a
  #   frame); that the host frame is 1/30 s is itself inferred (spec note 11.53 item 2).
  @PUR-HUD-MTR-002
  Scenario: The value told is the meter after whole host frames
    Given the chase is live and the busting meter is 0
    And one cop starts busting a stopped racer
    When two host frames have run and the host sends an update
    Then the update tells the client a meter value of 0.0167

  # Evidence [OBSERVED]: MRO ep3 rows 138528 to 138555: 0.2414, 0.1914, 0.1414, 0.0914, 0.0414, 0
  #   (0.05 a row, 0.5 per second), the 0 at 2672.668, the time of the busting-ended event (mode
  #   entity 1 event 17, spec note 9). The mode sends 119 values of field 2 in its 300 s: none
  #   while the meter rests.
  @PUR-HUD-MTR-003
  Scenario: A draining meter is told down to exactly zero and then no more
    Given the busting meter is 0.0414 and no cop is busting
    When the host sends its next update
    Then the update tells the client a meter value of 0
    And no meter value is sent in later updates while the meter stays at 0

  # Evidence [OBSERVED]: MRO ep2 row 30927 (608.949): field 2 is exactly 1.0 in the row of the
  #   bust (outcome code 1); no value of field 2 follows before the mode is deleted at 621.348.
  @PUR-HUD-MTR-004
  Scenario: A full meter is told as exactly 1 with the bust
    Given the busting meter is 0.9917 and one cop is busting a stopped racer
    When the meter fills and the racer is busted
    Then the update that tells the client of the bust carries a meter value of 1.0
    And no meter value is sent after it

  # ----------------------------------------------------------------------------------------------
  # The cooldown's progress (the mode's field 23)
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED, INFERRED]: OBSERVED - 18 official cooldowns of the timelines. Rows 0.1 s
  #   apart rise by 0.01 in the 13 of 10.0 s (drag ep2 rows 44062 to 44140; MRO 2517; Manu 1222,
  #   1457, 1897, 3734, 3973, 4666, 4920, 5814), by 0.00667 in the one of 15.0 s (drag ep2 rows
  #   49550 to 50334, 150 values) and by 0.005 in the 4 of 20.0 s (MRO 5418, 6892, 7108, 7315).
  #   The first values are 0.00333, 0.00667 or 0.01 (10.0 s), 0.00444 (15.0 s), 0.00167, 0.00333 or
  #   0.005 (20.0 s). INFERRED - the amount per host frame, from those first values being one, two
  #   or three frames' worth; the code that writes the field is not read (spec note 11.51).
  @PUR-HUD-CDP-001
  Scenario Outline: The cooldown progress grows by one frame's share of the cooldown in each host frame
    Given the pursuit is in a cooldown whose timer is <seconds> s
    When a host frame of 1/30 s runs
    Then the cooldown progress grows by <share>

    Examples:
      | seconds | share    |
      | 10.0    | 0.003333 |
      | 15.0    | 0.002222 |
      | 20.0    | 0.001667 |

  # Evidence [OBSERVED]: the first value of field 23 is in the row that moves the participants to
  #   the cooldown list and starts the timer: drag ep2 row 44062 (0.00333) and row 49550 (0.00444);
  #   the same in the other 16 cooldowns (first values as PUR-HUD-CDP-001).
  @PUR-HUD-CDP-002
  Scenario: The first progress value goes out with the cooldown's start
    Given a cooldown of 10.0 s starts
    When the host sends the update that tells the client the cooldown started
    Then that update carries a cooldown progress above 0
    And that progress is at most 0.01 (three host frames' share)

  # Evidence [OBSERVED]: drag ep2's second cooldown: 150 values of field 23 in its 15.0 s, one in
  #   every row from 978.080 to 992.980; MRO 5418: 200 values in 20.0 s.
  @PUR-HUD-CDP-003
  Scenario: The progress is told in every update of the cooldown
    Given the pursuit is in a cooldown whose timer is 15.0 s
    When three host frames (0.1 s) have run since the last update
    Then the next update tells the client the cooldown progress
    And that progress is 0.00667 above the value of the last update

  # Evidence [OBSERVED]: the 14 cooldowns that end in an escape: the last value before the end is
  #   0.990 to 0.998 (drag ep2 0.9978 at 992.980), and the row of the escape (outcome code 3)
  #   carries field 23 = 0 (drag ep2 row 50340; MRO rows 27991, 143214, 154408, 156489, 158663;
  #   Manu rows 12601, 15047, 16667, 40219, 41932, 48883, 50627, 59075). No row carries 1.0.
  @PUR-HUD-CDP-004
  Scenario: The progress is put back to zero with the escape and is never told as full
    Given the pursuit is in a cooldown and the last progress told to the client is 0.9978
    When the cooldown timer runs out and the racer has escaped
    Then the update that tells the client of the escape carries a cooldown progress of 0
    And no update carried a cooldown progress of 1.0

  # Evidence [OBSERVED]: the 4 cooldowns ended by a re-spot: field 23 = 0 in the re-spot's row
  #   (drag ep2 row 44145 after 0.1533; Manu 1457 rows 13972 and 14308; Manu 3973 row 41024 after
  #   0.1033).
  @PUR-HUD-CDP-005
  Scenario: The progress is put back to zero with a re-spot
    Given the pursuit is in a cooldown and the last progress told to the client is 0.1533
    When the pursuit is re-spotted
    Then the update that tells the client of the re-spot carries a cooldown progress of 0

  # ----------------------------------------------------------------------------------------------
  # The distance to the closest cop (the mode's field 54)
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED, INFERRED]: OBSERVED - drag ep2 sends field 54 in 1,730 rows of its 173 s
  #   (every row from row 41434, 0.2 s after the creation, with 35.36); MRO ep3 3,004 rows in
  #   302 s. INFERRED - that the value is the distance in metres from the racer to the nearest of
  #   the pursuit's cops: from the field's source (the ChaseInterface's ClosestCopDistance, spec
  #   note 11.51 section 1) and from the far-cop count changing where it crosses 40 (PUR-HUD-FAR-
  #   001). The value is not checked against the cops' recorded positions (spec note 11.51).
  @PUR-HUD-DST-001
  Scenario: The distance to the closest cop is told in every update
    Given the nearest of the pursuit's cops is 35.4 m from the racer
    When the host sends its next update
    Then the update tells the client a closest-cop distance of 35.4 m

  # Evidence [OBSERVED]: drag ep2's second cooldown (978.080 to 993.081): field 54 is in every one
  #   of its 150 rows.
  @PUR-HUD-DST-002
  Scenario: The distance to the closest cop is still told during a cooldown
    Given the pursuit is in cooldown
    And the nearest of the pursuit's cops moves from 80.0 m to 82.0 m from the racer
    When the host sends its next update
    Then the update tells the client a closest-cop distance of 82.0 m

  # ----------------------------------------------------------------------------------------------
  # The number of cops that are far away (the mode's field 56)
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED, INFERRED]: OBSERVED - with one cop (drag ep2, 32 changes): 0 in the rows
  #   whose field 54 is below 40 (39.91, 39.70, 39.50, 37.55) and 1 in those at 40 or more (40.13,
  #   40.06, 40.09, 41.23), each change in the row of that distance. With two cops (MRO ep3 from
  #   row 135634, Manu 1222 from row 11571): 2 when field 54 is 40 or more (40.02, 40.42, 44.68),
  #   1 when it is below (39.97, 38.21, 36.08). With three cops (Manu 3734 from row 38956): 3 at
  #   43.72 (row 39060), 2 and 1 below 40. EBX CopAudioInterface (mode #15) CopAmbienceInnerRadius
  #   40.0. INFERRED - that the value counts the cops at 40 m or more: the captures hold only the
  #   closest cop's distance, so the other cops' distances in the table are not observed. The
  #   CopAudioInterface code is not read (spec note 11.51).
  @PUR-HUD-FAR-001
  Scenario Outline: The far-cop count is the number of the pursuit's cops at 40 m or more
    Given the pursuit's cops are at these distances from the racer: <distances>
    When the host sends its next update
    Then the update tells the client a far-cop count of <count>

    Examples:
      | distances        | count |
      | 39.9 m           | 0     |
      | 40.1 m           | 1     |
      | 38.2 m and 60 m  | 1     |
      | 40.4 m and 60 m  | 2     |

  # Evidence [OBSERVED]: MRO ep3 row 135634 (2617.670): the second cop's join, the cop count 2 and
  #   field 56 = 2 in one row (closest 58.71 m); row 142592 (2748.777, in the cooldown): the cop
  #   count back to 1 and field 56 = 1 in one row. Manu 1222 row 11571: count 2 and field 56 = 2.
  @PUR-HUD-FAR-002
  Scenario: The far-cop count follows a cop that joins or is dropped, in the same update
    Given the pursuit's only cop is 58.7 m from the racer and the far-cop count is 1
    When a second cop joins the pursuit, farther than 40 m from the racer
    Then the update that tells the client of the join carries a far-cop count of 2

  # Evidence [OBSERVED]: the row that reports the chase over (Chase value 0) carries field 56 = 0
  #   in 14 of 14 modes of the timelines that have it, whatever field 54 says there (drag ep2 row
  #   50533 with 1015.11; MRO rows 28201, 143410, 154604, 156679, 158855; Manu rows 12788, 15238,
  #   16859, 40414, 42118, 49079, 50814, 59270).
  @PUR-HUD-FAR-003
  Scenario: The far-cop count is zero when the chase is reported over
    Given the racer escaped and the far-cop count is 1
    When the host tells the client the chase is over
    Then that update carries a far-cop count of 0

  # ----------------------------------------------------------------------------------------------
  # The timed loudhailer lines
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED]: 0x14466ca60, called last in every run of the mode's update 0x14466af70 with
  #   the frame time: the wait (+0x350) falls by it; at or below 0 an event is fired through
  #   0x144664050 and the wait is drawn anew. The trace has one more condition (a number behind
  #   the +0x328 property at most the state data's +0x84), taken here as holding; see the closing
  #   list. Spec note 11.54 item 8.
  @PUR-HUD-LHT-001
  Scenario: The loudhailer wait runs down in every host frame and a line is sent when it runs out
    Given the loudhailer wait is 0.02 s
    When a host frame of 1/30 s runs
    Then one timed loudhailer line is sent
    And a new loudhailer wait is drawn in that frame

  # Evidence [TRACED, INFERRED, OBSERVED]: TRACED - the new wait is lo + (hi - lo) x the next draw
  #   of the mode's own random stream (0x1434000f0, next 0x143400140), lo and hi read from the
  #   escape state's data at +0x74 and +0x78 in mode states 0 and 1, at +0x7c and +0x80 in state
  #   4 (live). Spec note 11.54 item 8. INFERRED - that these are SurrenderRequestMinTime 5.0 and
  #   SurrenderRequestMaxTime 7.0, ThreatenMinTime 5.0 and ThreatenMaxTime 15.0 (EBX
  #   escapegamemodestateprefab #20), from the order of the data's fields and from the rows.
  #   OBSERVED - drag ep3, waiting until +25.0: lines 6.2, 6.0 and 5.8 s apart; live: drag ep2's
  #   13 intervals are 6.3 to 14.1 s but for the one across its cooldown, MRO ep3's 27 are 5.2 to
  #   14.3 s; of all 185 intervals of the timelines 177 are 5.1 to 15.1 s (the 8 longer ones, up
  #   to 34.2 s, are not examined).
  @PUR-HUD-LHT-002
  Scenario Outline: The new wait is drawn from the range of the pursuit's state
    Given the pursuit is <state>
    When a new loudhailer wait is drawn
    Then the wait is at least <least> s and at most <most> s

    Examples:
      | state   | least | most |
      | waiting | 5.0   | 7.0  |
      | live    | 5.0   | 15.0 |

  # Evidence [TRACED, INFERRED, OBSERVED]: TRACED - the event fired is 0x6FA4E2D3 in mode states 0
  #   and 1 and 0x88E136DF in state 4 (spec note 11.54 item 8); EBX escapegamemodestateprefab
  #   wires the escape state's 0x6FA4E2D3 to its loudhailer #26 and 0x88E136DF to its loudhailer
  #   #27. INFERRED - that #26 and #27 are the mode's call selectors 3 and 4: spec note 11.51
  #   section 1 gives the eight loudhailers #25 to #32 as selectors 2 to 9, taken here in that
  #   order. OBSERVED - selector 3 only before a pursuit is live (drag ep2 +5.8; drag ep3 +5.9,
  #   +12.1, +18.1, +23.9; drag ep4 +5.9; MRO ep3 +5.9), selector 4 only once it is live (181
  #   calls), in 16 modes.
  @PUR-HUD-LHT-003
  Scenario Outline: The timed line of a <state> pursuit is the <line>
    Given the pursuit is <state>
    When the loudhailer wait runs out
    Then the host sends the <line> (<call>), naming the pursuit and one of its cops

    Examples:
      | state   | line              | call            |
      | waiting | pull-over request | mode selector 3 |
      | live    | threat            | mode selector 4 |

  # Evidence [TRACED, OBSERVED]: TRACED - the wait is also drawn where the racer enters the escape
  #   state (0x144667694-0x144667726), which is at the creation, when no pursuit is live yet. Spec
  #   note 11.54 item 8. OBSERVED - the first timed line's row is +5.79 to +6.20 s after the
  #   creation in 15 of 15 modes that live that long, those that are live from the start included
  #   (MRO 2517, 2926, 6892, 7108, 7315; Manu 1222, 1457, 1897, 3734, 3973, 4666, 4920, 5814),
  #   whose first line is the threat.
  @PUR-HUD-LHT-004
  Scenario: The first wait is drawn at the creation from the waiting range
    When a pursuit is created, whether or not it is live from the start
    Then its first loudhailer wait is at least 5.0 s and at most 7.0 s
    And its first timed line is sent when that wait has run out

  # Evidence [OBSERVED, INFERRED]: OBSERVED - the timed lines' rows, in seconds after the creation:
  #   drag ep4 (live at +8.1) 5.9, 12.1, 21.5, 30.4, 40.5, 52.6, 59.7; MRO ep3 (live at +7.2) 5.9,
  #   12.1, 21.5, 30.3, 40.4, 52.6, 59.6, and the two stay within 0.3 s of each other for their
  #   first 30 lines; drag ep2 (live at +8.9) 5.8, 12.1, 21.5, 30.4, 40.5. Live from the start:
  #   Manu 4666 5.9, 17.0, 26.6, 35.3, 45.5; MRO ep2 5.9, 17.1, 26.5; Manu 3734 5.8, 17.0. Waiting
  #   until +25.0: drag ep3 5.9, 12.1, 18.1, 23.9, 30.1. INFERRED - that every pursuit's random
  #   stream gives the same draws (about 0.45, 0.61, 0.44, 0.39, 0.51, 0.71, 0.21 of the range,
  #   which fit all three kinds); what seeds the stream is not traced (spec note 11.54 item 8).
  @PUR-HUD-LHT-005
  Scenario Outline: The timed lines come at the same times in every pursuit
    Given a pursuit that <goes live>
    And the pursuit has no cooldown in its first 60 s
    When the host has run its frames for 60 s since the creation
    Then timed lines were sent at these times after the creation, to 0.3 s: <times>

    Examples:
      | goes live                         | times                                          |
      | goes live 7.2 s after it is made  | 5.9, 12.1, 21.5, 30.4, 40.5, 52.6 and 59.7 s   |
      | is live from the start            | 5.9, 17.0, 26.6, 35.3 and 45.5 s               |
      | goes live 25.0 s after it is made | 5.9, 12.1, 18.1, 23.9 and 30.1 s               |

  # Evidence [TRACED, OBSERVED, INFERRED]: TRACED - the wait is drawn where the racer enters the
  #   escape state (0x144667694-0x144667726; spec note 11.54 item 8). OBSERVED - drag ep2: a
  #   threat at +40.5, the cooldown from +50.6, the re-spot at +52.2 with its list moves at +52.4,
  #   no threat at +52.6 where drag ep4 and MRO ep3 have theirs, the next threat at +59.4 and the
  #   later ones 0.3 to 0.4 s before drag ep4's. INFERRED - that the re-spot, which puts the racer
  #   back into the escape state, is such an entry: +52.3 plus the next draw's 7.1 s is +59.4.
  @PUR-HUD-LHT-006
  Scenario: A re-spot draws a new loudhailer wait
    Given a live pursuit whose loudhailer wait would run out 52.6 s after the creation
    And the pursuit went into cooldown 50.6 s after the creation
    When the pursuit is re-spotted 52.3 s after the creation
    Then a new loudhailer wait is drawn at the re-spot, from the live range
    And no timed line is sent 52.6 s after the creation

  # ----------------------------------------------------------------------------------------------
  # The loudhailer lines of the pursuit's events
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED]: all 231 host loudhailer calls of the timelines (mode selectors 2 to 8, 19
  #   and 45) carry two references: the mode and one police participant of the pursuit.
  @PUR-HUD-LHE-001
  Scenario: Every loudhailer line names the pursuit and one of its cops
    When the host sends a loudhailer line
    Then the line names the pursuit
    And the line names exactly one cop, and that cop is a participant of the pursuit

  # Evidence [OBSERVED]: mode selector 19 (the cooldown state's loudhailer, cooldown prefab #9,
  #   spec note 11.51 section 1) is called once at each of the 13 re-spots of the timelines and at
  #   no other time: in the re-spot's row (Manu 1457 rows 13972 and 14308, Manu 3973 row 41024) or
  #   in the row of its list moves up to 0.2 s later (drag ep2 row 44156; drag ep3 +32.9, +44.2,
  #   +65.8, +90.4; drag ep4 +392.7, +591.7, +824.1 row 116900, +939.3, +957.7).
  @PUR-HUD-LHE-002
  Scenario: A re-spot sends the re-spot line once
    Given the pursuit is in cooldown
    When the pursuit is re-spotted
    Then the host sends the re-spot line (mode selector 19) once, in the re-spot's update or within 0.2 s of it
    And that line is sent at no other time

  # Evidence [OBSERVED]: mode selector 7 is called once in each of the three pursuits that went
  #   live from the pull-over prompt, in the go-live's row or the next: drag ep2 row 41891 (+9.0,
  #   the row of the "ignored the pull-over" fine, 0.1 s after the go-live row 41887), drag ep4 row
  #   75023 (+8.1), MRO ep3 row 127600 (+7.2, the go-live row). It is in no pursuit that is live
  #   from the start and not in drag ep3, which went live at the 25.0 s limit without a prompt.
  @PUR-HUD-LHE-003
  Scenario: Going live from the pull-over prompt sends the "ignored the pull-over" line once
    Given a waiting pursuit whose pull-over prompt is shown
    When the racer drives off and the pursuit goes live
    Then the host sends one loudhailer line (mode selector 7) in the go-live's update or the next

  # Evidence [INFERRED, OBSERVED]: OBSERVED - mode selector 6 is called once in each of the three
  #   official busting runs that pass 0.6: MRO ep2 row 30851 (607.452), one row after the meter is
  #   first told above 0.6 (0.6167, row 30845); MRO ep3 row 138456 (2670.770), the row that tells
  #   0.6067 after 0.5767; drag ep3 row 65564, 1.6 s before its bust (its meter values are lost in
  #   the decode). INFERRED - that the trigger is the meter passing LoudhailerBustingThreshold 0.6
  #   (EBX escapegamemodestateprefab #20); the code is not read, and whether "at 0.6" counts is
  #   not known.
  @PUR-HUD-LHE-004
  Scenario: A busting meter that passes 0.6 sends the busting line once
    Given the chase is live and the busting meter is 0.5767 and filling
    When the meter passes 0.6
    Then the host sends one loudhailer line (mode selector 6) in the update that first tells a meter value above 0.6, or the next
    And no second busting line is sent while the meter stays above 0.6

  # Evidence [OBSERVED]: mode selector 2 is called once in the row of the bust (outcome code 1)
  #   in both official busts: MRO ep2 row 30927, drag ep3 row 65648. It is in no other row.
  @PUR-HUD-LHE-005
  Scenario: A bust sends the bust line in the bust's update
    Given the chase is live
    When the racer is busted
    Then the host sends one loudhailer line (mode selector 2) in the update that tells the client of the bust

# Not specified here, for want of exact evidence (spec note 1.4, 1.6, 7, 11.51, 11.54):
#   - Spottedness (field 25, "how well the cops see the player"): sent during cooldowns with values
#     from 0 to 1 (drag ep2 0.90 rising to 1.0 in 0.9 s, 0.7 s before its re-spot; 0 in a cooldown
#     nobody re-spots; rising and falling curves in MRO and Manu). It is not the re-spot rule's
#     ratio as traced, and its code is not read, so no rule;
#   - the closest-cop distance's exact rule: where it is measured from, the value in the rows that
#     end a chase (drag ep2 1015.11, MRO 2517 673.79), its value at creation (set in 4 of 18
#     creations) and what it holds with no cop;
#   - the far-cop count at exactly 40.0 m, and with cops both nearer and farther than 40 m beyond
#     the one two-cop case in the table;
#   - the start-of-pursuit loudhailer line (mode selector 45, fired by the CopAudioInterface; EBX
#     MinStartPursuitLoudhailerRange 5, MaxStartPursuitLoudhailerRange 30,
#     StartPursuitLoudhailerTimeout 6.0): seen +0.9 to +1.3 s after five creations that started
#     waiting (drag ep1 to ep4, MRO ep3) and +0.2 s after Manu 4920's; its trigger is not traced;
#   - the line at the 25.0 s limit (mode selector 5, drag ep3 row 60584 only) and the line at a
#     surrender (mode selector 8, drag ep1 row 39842 only): one row each; mode selector 9 is in
#     no capture;
#   - which cop speaks a line when the pursuit has several (drag ep4 names 15 different cops);
#   - the timed line's extra condition (a number at most the state data's +0x84, by the data's
#     field order ThreatenMaxHeatLevel 9): the number is not identified, and no official pursuit
#     is above heat 6;
#   - whether the loudhailer wait runs, and what it sends, during a cooldown and in mode states
#     other than 0, 1 and 4;
#   - the exact draws of the mode's random stream and what seeds it;
#   - the CopAudioInterface's on/off value (field 32): true at 17 of 18 creations, changes in MRO
#     7315 (false at 3032.180, true at 3041.280), Manu 1897 and Manu 4920: not traced;
#   - the Chase field's updates that carry only its flag (49 in the six timelines): not traced;
#   - the per-player PursuitInfo values and the Cops sub-level's PursuitMaps (player to
#     PursuitInfo, player to participant; it changes when a participant joins or leaves, drag
#     789.581 row 39657): their groups and membership rules are not read;
#   - the illegal-activity object's eight per-frame drift values (its fields 11 to 18) and its
#     host calls 9 and 10: identified only;
#   - what the game shows or plays for each value and line: not traced on the client side.
