# Status: DRAFT (not approved)
#
# Sources named in the evidence comments (all in the private research workspace):
#   "spec note" = research note "Pursuit specification - 2026-12-03" (section numbers given);
#   "prompt listing" = the trace listings of the client's prompt update 0x14466cb40 and of its
#   go-live routine 0x14466a8d0, kept with the police trace notes (rounds r5 and r8);
#   addresses are virtual addresses in the game client image;
#   EBX = installed game content; captures are named by their research names (drag ep1-ep4,
#   E1026 ep1-ep4, Manu, MRO ep1-ep3, TT020 ep4-ep6), with the mode's number where two names could
#   be confused; times are seconds from the pursuit's creation unless a capture clock is given;
#   rows are capture row numbers of the grounding decodes.
# TRACED in this file means the spec note records the behaviour as traced in the client. For the
# prompt rule and the go-live routine the draft's author also read the prompt listing itself; the
# comparisons quoted (strict or not) are from that listing.
# Official row times are the client capture's times. They come 0.03 to 0.33 s after the host's
# decision (spec note 11.42), so a row time is evidence for a host time, never the host time itself.

Feature: Police pursuit - pull-over prompt and the chase going live
  A pursuit that starts at heat 0 or 1 is not live at first: the racer may still pull over. When
  the racer slows down the host shows the pull-over prompt. The chase goes live when the racer
  drives off after the prompt's least time, when a time limit runs out, or when a fine lifts the
  heat above 1. Some recorded high-heat pursuits already carry the activation fine in their
  creation snapshot. TT020 episode 5 receives it later. Going live closes the prompt and charges
  the "ignored the pull-over" offence.

  Background:
    Given a pursuit of one racer
    And these installed values: surrender heat threshold 1 (SurrenderHeatLevelThreshold), prompt delay 0.0 s (SurrenderPromptDelayTime), prompt start speed 20 mph (SurrenderStartSpeedMph), prompt end speed 30 mph (SurrenderEndSpeedMph), least prompt time 4.0 s (MinSurrenderPromptTime), time allowed without stopping 25.0 s (SurrenderAllowedTimeWithoutStopping), time allowed in total 30.0 s (SurrenderAllowedTimeTotal)
    And "the host frame" is one run of the game mode's update with its frame time dt
    And a pursuit is "waiting" (no prompt shown yet, state 0), "prompting" (the prompt is shown, state 1) or "live" (state 4)
    And "the prompt clock" is the pursuit's own count of the time it has spent waiting or prompting
    And "the racer's speed" is the size of its car's velocity, all three directions counted
    And "the go-live events" are event 36 on the mode's second part and events 60, 61, 63 and 64 on its first part

  # ----------------------------------------------------------------------------------------------
  # How a pursuit starts: waiting or live
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED, INFERRED]: OBSERVED - pursuits created at heat 0 or 1 carry no prompt, can-surrender
  #   or live flag (fields 9, 10 and 12 unset in the creation row) and send no go-live event until
  #   later: drag ep2 (snapshot values [1, 0, 4], row 41422; live at +8.902), drag ep3 ([0, 0, 4],
  #   row 59270; live at +25.0), MRO ep3 (mode 5418, [0, 0, 8], row 127205; live at +7.2), E1026
  #   ep4 ([0, 0, 4], row 30043; surrendered, never live). INFERRED - that the prompt clock starts
  #   at 0 at the creation: drag ep3 goes live exactly 25.000 s after its creation row.
  #   Spec note 1.1, 1.3, 11.12.
  @PUR-ACT-NEW-001
  Scenario Outline: A pursuit created at heat <heat> waits before it is live
    When a pursuit is created at heat <heat>
    Then the pursuit is waiting
    And its prompt clock is 0 s
    And the client is told neither that the prompt is shown nor that the chase is live

    Examples:
      | heat |
      | 0    |
      | 1    |

  # Evidence [TRACED, OBSERVED]: TRACED - the mode tests the BustingEnabled property on the
  #   activation path (0x14466b415 to 0x14466b42c). Its timing relative to creation serialization
  #   is unresolved for TT020 ep5 (spec note 11.50). OBSERVED - E1026 ep3 (values
  #   [2, 0, 4], entries (0, 0), (16, 500), row 23014), MRO ep2 ([2, 0, 8], entries (0, 0),
  #   (11, 50), (16, 450), row 29293), TT020 ep4 ([5, 5, 7], (0, 450), (9, 50), row 152846) and
  #   TT020 ep6 ([5, 5, 7], (0, 385), (10, 115), row 157051): the creation snapshot already holds
  #   the IgnoredSurrender entry (action 0), and none of the four ever changes fields 9, 10 or 12.
  #   Spec note 1.1, 1.3, 11.12. One official pursuit, TT020 ep5, does not follow this at the
  #   creation instant; it is in the list that closes this file.
  @PUR-ACT-NEW-002
  Scenario Outline: The recorded <episode> pursuit is live from the start
    Given the recorded <episode> starting conditions
    When the pursuit is created at heat <heat>
    Then the pursuit is live from its creation
    And the creation's list of fines already holds the "ignored the pull-over" entry (IgnoredSurrender)
    And the pull-over prompt is never shown in that pursuit

    Examples:
      | episode   | heat |
      | E1026 ep3 | 2    |
      | MRO ep2   | 2    |
      | TT020 ep4 | 5    |
      | TT020 ep6 | 5    |

  # Evidence [OBSERVED]: the go-live events of a pursuit created live are in a later row than its
  #   creation: E1026 ep3 +0.201; MRO ep2 +0.099 (row 29299, creation row 29293); TT020 ep4
  #   +0.101; TT020 ep6 +0.098. What sets the delay is not traced (spec note 11.47 "a
  #   created-active mode's one-frame delay"; 11.50 "[36] one send later").
  @PUR-ACT-NEW-003
  Scenario Outline: A pursuit created live receives its go-live events in a later row
    Given the recorded pursuit <episode>
    When that pursuit is created live
    Then its go-live events appear in a later row

    Examples:
      | episode   |
      | E1026 ep3 |
      | MRO ep2   |
      | TT020 ep4 |
      | TT020 ep6 |

  # Evidence [TRACED, OBSERVED]: TRACED - the same test (BustingEnabled, 0x14466b42c) holds at any later
  #   fine: a total above the threshold's heat makes the mode live at once. OBSERVED - MRO ep1
  #   (mode 2517): created at 155 (ExcessiveSpeeding, heat 1); live at +0.296 (flags and go-live
  #   events in row 26965), with Racing +345 and IgnoredSurrender +0 in row 26970. E1026 ep1:
  #   created 175.690, live 176.190 (row 8775), Racing +405 then IgnoredSurrender +0. Manu ep1:
  #   229.986 -> 230.284. Spec note 1.3, 11.12. The Racing fine's amount is the fines feature's.
  @PUR-ACT-NEW-004
  Scenario: A fine that lifts the heat above 1 makes a waiting pursuit live at once
    Given a waiting pursuit whose fine total is 155 (heat 1)
    And its prompt clock is 0.3 s
    When the racer is fined for Racing and the fine total becomes 500 (heat 2)
    Then the pursuit goes live in that host frame

  # ----------------------------------------------------------------------------------------------
  # The prompt clock
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, INFERRED]: TRACED - the mode's update 0x14466af70 calls the prompt update 0x14466cb40
  #   once per run while the mode is not live (state +0x37c not 4, 0x14466b014) with the run's
  #   frame time (0x14466b032); the prompt update adds it to the clock (+0x388) in states 0 and 1
  #   (0x14466cb64-0x14466cb71). INFERRED - that this update runs on the host's 1/30 s update walks
  #   with dt = 1/30 s (the pass and its dt are not traced). Spec note 11.13, 11.53 items 1-2.
  @PUR-ACT-CLK-001
  Scenario Outline: The prompt clock counts every host frame while the pursuit is <state>
    Given a <state> pursuit whose prompt clock is 10.0 s
    When the host runs one frame of 1/30 s
    Then the prompt clock is 10.0 s plus 1/30 s

    Examples:
      | state     |
      | waiting   |
      | prompting |

  # Evidence [TRACED]: the mode's update runs the prompt update only while the mode is not live
  #   (0x14466b014), and the prompt update leaves the clock alone above state 1 (0x14466cb67).
  #   Spec note 11.53 item 1.
  @PUR-ACT-CLK-002
  Scenario: A live pursuit shows no prompt
    Given a live pursuit
    When the racer's speed falls to 0 mph
    Then the pull-over prompt is not shown
    And the pursuit stays live

  # ----------------------------------------------------------------------------------------------
  # The prompt is shown
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - prompt update, state 0 (0x14466cd64-0x14466ce3f): once the clock
  #   has reached the prompt delay and the racer's car is slower than the start speed (squared
  #   speeds, 0x14466cdfb), the state becomes 1, one of the mode's flags is set true (+0x318) and
  #   the earliest go-live time (+0x38c) is the clock plus MinSurrenderPromptTime. OBSERVED - the prompt flag
  #   (field 9) turns true at drag ep1 792.280 (row 39796), drag ep2 +1.702 (row 41518), drag ep4
  #   +4.09, E1026 ep2 300.993 (row 15400), E1026 ep4 +1.096 (row 30112), MRO ep3 +3.1 (row
  #   127376). Spec note 11.12, 11.13, 11.24.
  @PUR-ACT-PRM-001
  Scenario: Slowing below 20 mph shows the pull-over prompt
    Given a waiting pursuit whose prompt clock is 2.0 s
    When a host frame runs with the racer's speed at 10 mph
    Then the host tells the client that the pull-over prompt is shown (prompt flag true)
    And the pursuit is prompting
    And it cannot go live by the racer's speed before its prompt clock reaches 6.0 s

  # Evidence [TRACED]: the comparison is strict (the prompt is skipped when the squared speed is at
  #   or above the squared start speed, 0x14466ce02). Prompt listing; spec note 11.12.
  @PUR-ACT-PRM-002
  Scenario: A racer at exactly 20 mph gets no prompt
    Given a waiting pursuit whose prompt clock is 2.0 s
    When a host frame runs with the racer's speed at exactly 20 mph
    Then the pull-over prompt is not shown
    And the pursuit is still waiting

  # Evidence [TRACED]: state 0 does nothing while the prompt delay is above the clock
  #   (0x14466cd64-0x14466cd74); the prompt can show from the frame the clock reaches the delay.
  #   The installed delay is 0.0 s, so with the installed content this never holds a prompt back;
  #   the scenario uses 5.0 s to state the rule. Spec note 11.13.
  @PUR-ACT-PRM-003
  Scenario: The prompt is not shown before the prompt delay
    Given the prompt delay is 5.0 s instead of the installed 0.0 s
    And a waiting pursuit whose racer drives at 10 mph
    When the host runs its frames
    Then the pull-over prompt is not shown while the prompt clock is below 5.0 s
    And it is shown in the frame the prompt clock reaches 5.0 s

  # Evidence [TRACED]: state 0 reads the racer's car before the speed test and does nothing
  #   without one (0x14466cd7a-0x14466cdc3). Prompt listing.
  @PUR-ACT-PRM-004
  Scenario: A racer without a car gets no prompt
    Given a waiting pursuit whose prompt clock is 2.0 s
    And the racer has no car
    When a host frame runs
    Then the pull-over prompt is not shown
    And the pursuit is still waiting

  # Evidence [TRACED, INFERRED]: TRACED - the speed compared is the sum of the squares of the car's three
  #   velocity components (0x14466cddc-0x14466cdf8, and 0x14466cc2e-0x14466cc4a for the end speed),
  #   against a stored square (+0x380, +0x384). INFERRED - that the stored squares are the installed
  #   20 mph and 30 mph in metres per second (1 mph = 0.44704 m/s); where they are worked out was
  #   not read. Prompt listing; spec note 11.12 (the official fit used the same conversion).
  @PUR-ACT-PRM-005
  Scenario: A car moving slowly forward but falling fast is not slow
    Given a waiting pursuit whose prompt clock is 2.0 s
    And the racer's car moves 5.0 m/s forward and 10.0 m/s downward (11.18 m/s, 25.0 mph)
    When a host frame runs
    Then the pull-over prompt is not shown

  # Evidence [TRACED]: only state 0 sets the prompt flag and the earliest go-live time; state 1
  #   has no path back to state 0 and does not write +0x38c (0x14466cbb7-0x14466cd56). Prompt
  #   listing.
  @PUR-ACT-PRM-006
  Scenario: The prompt is shown once and its least time is not started again
    Given a pursuit that showed the prompt when its prompt clock was 2.0 s
    And the racer speeds up to 50 mph and slows to 10 mph again when the prompt clock is 5.0 s
    When the host runs its frames
    Then the host does not tell the client a second time that the prompt is shown
    And the pursuit can go live by the racer's speed once its prompt clock reaches 6.0 s

  # ----------------------------------------------------------------------------------------------
  # Going live because the racer drives off
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - prompt update, state 1 (0x14466cbb7-0x14466cc5a): when the clock
  #   is at or past the earliest go-live time (the step is skipped only while the clock is below
  #   it, 0x14466cbc6) and the racer's car is faster than the end speed, the state becomes 4.
  #   OBSERVED - drag ep4: prompt +4.09, live flag +8.103 (4.013 s later); MRO ep3: prompt +3.1,
  #   live +7.2 (4.1 s later). Spec note 11.12, 11.13.
  @PUR-ACT-GO-001
  Scenario: Driving off above 30 mph once the least prompt time has passed makes the chase live
    Given a pursuit that showed the prompt when its prompt clock was 2.0 s
    And the racer's speed is 50 mph
    When a host frame brings the prompt clock to 6.0 s
    Then the pursuit goes live in that frame

  # Evidence [TRACED]: as PUR-ACT-GO-001; the earliest go-live time is the clock at the prompt
  #   plus 4.0 s, and the test is "clock at or past it" (0x14466cbbf-0x14466cbc6). Spec note 11.13.
  @PUR-ACT-GO-002
  Scenario: Driving off before the least prompt time has passed does not make the chase live yet
    Given a pursuit that showed the prompt when its prompt clock was 2.0 s
    And the racer's speed is 50 mph from the time the prompt clock is 3.0 s
    When the host runs its frames while the prompt clock is below 6.0 s
    Then the pursuit is still prompting

  # Evidence [TRACED]: the comparison is strict (the step is skipped when the squared speed is at
  #   or below the squared end speed, 0x14466cc54). Prompt listing; spec note 11.12.
  @PUR-ACT-GO-003
  Scenario: A racer at exactly 30 mph does not make the chase live
    Given a pursuit that showed the prompt when its prompt clock was 2.0 s
    And its prompt clock is 7.0 s
    When a host frame runs with the racer's speed at exactly 30 mph
    Then the pursuit is still prompting

  # Evidence [TRACED, OBSERVED]: TRACED - as PUR-ACT-GO-001: past the earliest go-live time the state stays
  #   1 in every frame the car is not faster than the end speed. OBSERVED - drag ep2: prompt
  #   +1.702 (row 41518), live +8.902 (row 41887), 7.2 s later; the rule run over the official
  #   racer's speeds goes live 0.118 s before that row (drag ep4: 0.287 s before). Spec note 11.12.
  @PUR-ACT-GO-004
  Scenario: A racer that stays slow keeps the prompt until it drives off
    Given a pursuit that showed the prompt when its prompt clock was 2.0 s
    And the racer's speed is 10 mph until the prompt clock is 8.0 s and 50 mph from then on
    When the host runs its frames
    Then the pursuit is still prompting while the prompt clock is below 8.0 s
    And it goes live in the first frame with the racer above 30 mph

  # Evidence [TRACED]: state 1 reads the racer's car before the speed test and does nothing
  #   without one (0x14466cbcc-0x14466cc15). Prompt listing.
  @PUR-ACT-GO-005
  Scenario: A racer without a car does not make the chase live by speed
    Given a pursuit that showed the prompt when its prompt clock was 2.0 s
    And its prompt clock is 7.0 s
    And the racer has no car
    When a host frame runs
    Then the pursuit is still prompting

  # ----------------------------------------------------------------------------------------------
  # Going live because a time limit runs out
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - the prompt update first tests the state's time limit
  #   (0x14466cb69-0x14466cb9c): in state 0 the clock against SurrenderAllowedTimeWithoutStopping,
  #   going live when the clock is at or past it. OBSERVED - drag ep3 (the racer never below 20
  #   mph): live flag and go-live events exactly 25.000 s after the creation (row 60584), and no
  #   prompt flag at any time. Spec note 11.12, 11.13.
  @PUR-ACT-CAP-001
  Scenario: A racer that never slows below 20 mph is chased for real after 25.0 s
    Given a waiting pursuit whose racer drives at 60 mph all the time
    When a host frame brings the prompt clock to 25.0 s
    Then the pursuit goes live in that frame

  # Evidence [TRACED]: in state 1 the limit tested is SurrenderAllowedTimeTotal
  #   (0x14466cb92-0x14466cb9c). No official pursuit reaches it. Spec note 11.12, 11.13.
  @PUR-ACT-CAP-002
  Scenario: A racer that stays stopped at the prompt is chased for real after 30.0 s
    Given a pursuit that showed the prompt when its prompt clock was 2.0 s
    And the racer's speed is 0 mph from then on
    When a host frame brings the prompt clock to 30.0 s
    Then the pursuit goes live in that frame

  # Evidence [TRACED]: the time limit is tested before the state's own rule (0x14466cb69-0x14466cb9c
  #   come before 0x14466cba1), and a pursuit that has just gone live skips both rules. Spec note
  #   11.13.
  @PUR-ACT-CAP-003
  Scenario: The time limit is checked before the prompt
    Given a waiting pursuit
    When a host frame brings the prompt clock to 25.0 s with the racer's speed at 10 mph
    Then the pursuit goes live in that frame
    And the pull-over prompt is not shown

  # Evidence [TRACED]: state 1 is tested against SurrenderAllowedTimeTotal only (0x14466cb7f).
  #   Spec note 11.13.
  @PUR-ACT-CAP-004
  Scenario: Once the prompt is shown the 25.0 s limit no longer applies
    Given a pursuit that showed the prompt when its prompt clock was 24.0 s
    And the racer's speed is 50 mph from then on
    When a host frame brings the prompt clock to 25.0 s
    Then the pursuit is still prompting
    And it goes live in the frame the prompt clock reaches 28.0 s

  # Evidence [TRACED]: the time limit is tested before the racer's car is read
  #   (0x14466cb69-0x14466cb9c, before 0x14466cbcc and 0x14466cd7a). Prompt listing.
  @PUR-ACT-CAP-005
  Scenario: The time limit runs out for a racer without a car too
    Given a waiting pursuit whose racer has no car
    When a host frame brings the prompt clock to 25.0 s
    Then the pursuit goes live in that frame

  # ----------------------------------------------------------------------------------------------
  # What going live does
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - going live (inline at 0x14466cc5a-0x14466cd51, and the routine
  #   0x14466a8d0 used by the time limits) sets the state to 4, writes the three flags (+0x310
  #   false, +0x318 false, +0x320 true) and fires its events in the one call. OBSERVED - drag ep2
  #   row 41887 (+8.902): fields 9 false, 10 false, 12 true, mode entity 2 [36] and entity 1
  #   [60, 61, 63, 64]; MRO ep3 row 127600 (+7.2): the same. The two events share a row in 26 of
  #   the 27 official rows with event 36 in the six decodes; the 27th is MRO ep3's second event 36
  #   (the bust feature's). Drag ep4 has the flags at +8.103 and the two events at +8.296 (row
  #   75033): the host's send pacing is not traced. Which of the three traced flags is which
  #   field is not traced; the fields are named from the rows. Spec note 1.3, 11.51.
  @PUR-ACT-ROW-001
  Scenario: Going live after the prompt closes the prompt and is told to the client
    Given a prompting pursuit
    When the pursuit goes live
    Then the host tells the client that the pull-over prompt is closed (prompt flag false)
    And that the racer can no longer surrender (can-surrender flag false)
    And that the chase is live (live flag true)
    And the host sends the go-live events

  # Evidence [OBSERVED]: a pursuit that goes live without having shown the prompt sends fields 10
  #   false and 12 true and the go-live events, and no field 9: drag ep3 +25.0 (row 60584), MRO
  #   ep1 row 26965, E1026 ep1 row 8775, TT020 ep5 +0.197. Spec note 11.51 (the wire fixtures).
  @PUR-ACT-ROW-002
  Scenario: Going live without a prompt sends no "prompt closed"
    Given a waiting pursuit
    When the pursuit goes live
    Then the host tells the client that the racer can no longer surrender (can-surrender flag false)
    And that the chase is live (live flag true)
    And the host sends the go-live events
    And the host tells the client nothing about the prompt flag

  # Evidence [TRACED, OBSERVED]: TRACED - going live reports IgnoredSurrender (action 0) for the racer
  #   through the fine reporter 0x1446305c0 (0x14466cd44-0x14466cd51 inline in the prompt update;
  #   0x14466a9e0-0x14466a9ed in the go-live routine), in the same call that sets the state and
  #   the flags. OBSERVED - every official chase that went live after an ignored pull-over has one
  #   IgnoredSurrender fine: drag ep2 +80 (row 41891, 0.101 s after the go-live row 41887), drag
  #   ep3 +285 (row 60584, the go-live row), drag ep4 +125 (row 75023), MRO ep3 +450 (0.099 s
  #   after row 127600), TT020 ep5 +405 (row 154839). Spec note 1.3, 11.14. The amount (the top-up
  #   to 500), the fine limit that passes it once in a pursuit and the heat it brings are the
  #   fines and heat features'; the example's 80 is drag ep2's.
  @PUR-ACT-ROW-003
  Scenario: Going live raises the "ignored the pull-over" offence
    Given a prompting pursuit whose fine total is 420
    When the pursuit goes live
    Then the "ignored the pull-over" offence (IgnoredSurrender) is raised for the racer in that frame
    And the racer is charged for it once, with 80

  # Evidence [TRACED]: the go-live routine 0x14466a8d0 returns at once when the state is 2 or 4
  #   (0x14466a8e6-0x14466a8f4), before its flags, its events and its IgnoredSurrender report; the
  #   prompt update's own go-live is reached only in state 1. Prompt listing. (MRO ep3's second
  #   event 36, at 2672.668, comes from the busting meter and is the bust feature's: spec note
  #   11.41.)
  @PUR-ACT-ROW-004
  Scenario: A pursuit goes live only once
    Given a live pursuit
    When a fine lifts its heat from 2 to 3
    Then the host does not send the go-live events again
    And the "ignored the pull-over" offence is not charged again

# Not specified here, for want of exact evidence (spec note 1.3, 11.13, 11.47, 11.50, 11.53):
#   - TT020 ep5 (mode 7108): created at heat 5 not live, with only (10, 95) in its snapshot; live at
#     +0.197 with IgnoredSurrender +405 as a call and fields 10 false, 12 true. TT020 ep4 and ep6,
#     also heat 5, are created live. The condition that distinguishes them is not traced;
#   - what sets the 0.098 to 0.201 s between a live creation and its go-live events (PUR-ACT-NEW-003
#     states only what the four rows show);
#   - which row carries what at going live: drag ep2 and MRO ep3 have the flags, the heat and the
#     events in one row and the IgnoredSurrender fine 0.1 s later; drag ep4 has the flags, the heat
#     and the fine at +8.103 and the events at +8.296. The host's send pacing is not traced;
#   - the mode's states 2 and 3. The listings next to the prompt update show a state 3, set when
#     the racer leaves the escape state while the pursuit is waiting or prompting (0x14466966d,
#     with two of the mode's three flags cleared), a go-live when the racer enters the escape
#     state again in state 3 (0x14466772e), and a state 2 set by an event handler (0x1446638d9).
#     None is recorded in the spec note and no official episode shows them; to be read in full
#     before they become scenarios;
#   - SurrenderRequestMinTime 5 and SurrenderRequestMaxTime 7 (EBX): no use found in the traced
#     update;
#   - what the prompt's own event (0x4f3af01d, fired when the prompt is shown) and the go-live
#     events 60, 61, 63 and 64 do in the client: observed or traced as sent, their effect not traced
#     (the fines switched off during the prompt are the fines feature's);
#   - the Racing fine of amount 0 that follows a go-live inside an event by 0.2 to 0.4 s (TT020):
#     its path is not traced (spec note 11.15);
#   - the heat told at going live (2, in the go-live row or with the top-up fine) and the amount
#     of the IgnoredSurrender fine: the heat and fines features' (spec note 1.3, 1.4);
#   - where the two squared speeds (+0x380, +0x384) are worked out from the installed mph values;
#   - the timer that runs while waiting or prompting and fires an unresolved event (0x14466ca60,
#     spec note 11.54 item 8);
#   - whether the prompt clock is exactly the 32-bit sum of 1/30 s frame times (750 frames for
#     25.0 s): the frame time is INFERRED, as in the sight feature.
