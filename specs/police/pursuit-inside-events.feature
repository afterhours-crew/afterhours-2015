# Status: DRAFT (not approved)
#
# Sources named in the evidence comments (all in the private research workspace):
#   "spec note" = research note "Pursuit specification - 2026-12-03" (section numbers given);
#   client addresses are in the game client image (RVA = file offset + 0x140000000);
#   EBX = installed game content (objects are named by their number in their layer, "#53");
#   "MRO" = the official capture of the Outlaw 02 story run; its three pursuits inside Time Trial 020
#   are named TT020 ep4, ep5 and ep6 (modes 6892, 7108, 7315); rows are capture row numbers and
#   capture times are the capture's own clock in seconds.
# TRACED in this file means the spec note records the behaviour as traced in the client or read in
# the installed content; the draft's author read the note, not the disassembly.
# Official row times are the client capture's times. They come 0.03 to 0.33 s after the host's
# decision (spec note 11.42), so a row time is evidence for a host time, never the host time itself.
# How a sighting and an offence turn into a pursuit, the fine amounts, the heat thresholds, the
# cooldown and the escape are other features' rules; this file only says what an event changes.

Feature: Pursuits inside an event (Time Trial 020 story run)
  The Outlaw time trial (Time Trial 020, story variant) brings its own police. The event has three
  patrol cars of its own, which appear only when the racer's game asks for them along the route,
  and its own heat range: a pursuit that starts during the run begins at heat 5 (shown to the
  player as heat level 3) and cannot go above heat 7. Such a pursuit is live within 0.2 s and its fine
  total is brought to 500. The official story run had three pursuits in one run, each escaped.

  Background:
    Given a racer who has started Time Trial 020 (story variant) from its start area
    And the event's installed heat range: minimum 5, maximum 7 (PursuitHeatInstance MinHeatLevel, MaxHeatLevel)
    And the event's three installed patrols, each not spawning by itself (AutoSpawn false) and needing no heat (RequiredHeat 0), with fixed start positions (EnableRandomPatrolPositions false)
    And "the race clock" counts from the creation of the event's countdown
    And "a patrol request" is the message the racer's game sends when the racer drives through one of the event's three patrol triggers

  # ----------------------------------------------------------------------------------------------
  # The event's heat range
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - the mode's heat set-up 0x144601af0 asks the
  #   PursuitHeatManager's range getter 0x14462dd20 for the pursued participant (call at
  #   0x144601bab); when a PursuitHeatInstance added an entry for that participant the getter
  #   returns the entry's (min, max) (0x14462de21-0x14462de69); the mode sets its heat to the
  #   minimum (0x144601bb0-0x144601bbc) and its cap from the heat table at the maximum. EBX:
  #   layer1_time_trial_020_schematic #16 and #1 (5..7), linked to the two start areas (field
  #   0x192280e2). Spec note 11.46 item 3, 11.50 item 1. OBSERVED - MRO rows 152846, 154829,
  #   157051: creation values [5, 5, 7] and field 16 = 5 in all three. Spec note 3.
  @PUR-EVT-RNG-001
  Scenario: A pursuit that starts during the time trial begins at heat 5 with the range 5 to 7
    When a pursuit of the racer is created during the run
    Then the pursuit's heat is 5
    And the pursuit's lowest heat is 5
    And the pursuit's highest heat is 7

  # Evidence [TRACED, OBSERVED]: TRACED - the range getter 0x14462dd20 returns the free-roam range
  #   from the manager's own data when the participant has no instance entry (0x14462de72 on); the
  #   entries are kept per participant (0x14462be60: map[participant] = (min, max)). Spec note
  #   11.46 item 3. OBSERVED - every MRO creation outside TT020 carries the free-roam maximum 8
  #   (MRO ep3, created 2462.069: values [0, 0, 8]). Spec note 3.
  @PUR-EVT-RNG-002
  Scenario: A racer the event gave no heat range gets the free-roam range
    Given a second racer in free roam who has completed Outlaw 01 only
    When a pursuit of the second racer is created while the first racer is in the time trial
    Then the second racer's pursuit has lowest heat 0 and highest heat 8
    And its heat is not raised to 5

  # Evidence [TRACED]: the PursuitHeatInstance's "participant removed" handler 0x144630a00 (and
  #   "group removed" 0x144630c10) calls the manager's 0x144635630, which erases the participant's
  #   entry (0x14462cb00); the getter then returns the free-roam range. Spec note 11.46 item 3.
  #   When the event removes the racer is not traced (see the closing list).
  @PUR-EVT-RNG-003
  Scenario: After the event has taken the racer out of its heat range, a new pursuit gets the free-roam range
    Given the event has removed the racer from its heat range
    And the racer has completed Outlaw 01 only
    When a pursuit of the racer is created
    Then the pursuit has lowest heat 0 and highest heat 8

  # Evidence [OBSERVED]: MRO TT020 ep4, ep5, ep6: field 16 is 5 at creation and never changes
  #   (heat sequence [5]) while the totals end at 505, 695 and 655; by the fine total alone these
  #   are heat 2 (thresholds 100, 500, 1500, ...; spec note 1.4). Spec note 3, 8.
  @PUR-EVT-RNG-004
  Scenario Outline: The heat stays at 5 while the fine total alone would give less (<episode>)
    Given a pursuit created during the run
    When its fine total reaches <total> and the pursuit ends
    Then its heat was 5 from its creation to its end
    And no heat change was reported

    Examples:
      | episode | total |
      | ep4     | 505   |
      | ep5     | 695   |
      | ep6     | 655   |

  # Evidence [TRACED, INFERRED]: TRACED - the mode's cap (+0x1ec) is taken from the heat table at
  #   the range's maximum, 7 inside the event (0x144601af0; spec note 11.46 item 3). INFERRED -
  #   that the cap holds the heat at 7: the same cap field holds a free-roam pursuit at its
  #   maximum (drag ep4 stays at heat 4 under the cap of 4 with a total of 23,040; spec note 3);
  #   no capture shows a heat above 5 inside the event. Heat 8 needs a total of 14,000 (EBX
  #   CopFineTracker HeatLevels; spec note 1.4).
  @PUR-EVT-RNG-005
  Scenario: The heat inside the event does not go above 7
    Given a pursuit created during the run
    When its fine total reaches 14,000
    Then its heat is 7

  # ----------------------------------------------------------------------------------------------
  # The pursuit is live at once
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED]: MRO TT020. ep4 (row 152846): created with entries (IgnoredSurrender 450),
  #   (Speeding 50), activation row [36] at +0.101. ep6 (row 157051): created with
  #   (IgnoredSurrender 385), (ExcessiveSpeeding 115), activation at +0.098. ep5 (row 154829):
  #   created with (ExcessiveSpeeding 95) only; IgnoredSurrender +405 as a fine together with the
  #   activation at +0.197 (row 154839). In all three the total is 500 once the pursuit is live.
  #   What makes ep5's top-up travel after the creation instead of in it is not traced (spec note
  #   11.13, 11.50); this scenario states only what holds for all three. Spec note 1.3, 3.
  @PUR-EVT-ACT-001
  Scenario Outline: A pursuit inside the event is live within 0.2 s and its total is brought to 500 (<episode>)
    Given a pursuit is created during the run for the offence <offence> with a fine of <fine>
    When 0.2 s have passed since its creation
    Then the pursuit is live (the chase has started)
    And one fine for ignoring the police (IgnoredSurrender) of <top-up> has been charged
    And the fine total is 500

    Examples:
      | episode | offence           | fine | top-up |
      | ep4     | Speeding          | 50   | 450    |
      | ep5     | ExcessiveSpeeding | 95   | 405    |
      | ep6     | ExcessiveSpeeding | 115  | 385    |

  # Evidence [OBSERVED, INFERRED]: OBSERVED - MRO TT020: a Racing fine of 0 (action 16) as a fine
  #   message at +0.402 (ep4, capture time 2941.480), +0.398 (ep5, 2978.282, row 154851) and
  #   +0.398 (ep6), each after the IgnoredSurrender top-up. INFERRED - it is the pursuit's
  #   street-racing offence report passing its repeat limit for the first time, its amount being
  #   the top-up to 500, which is already reached: no caller of the activation's fine routine
  #   passes action 16 (spec note 11.15). Spec note 1.3.
  @PUR-EVT-ACT-002
  Scenario Outline: A Racing fine of 0 follows the creation by about 0.4 s (<episode>)
    Given a pursuit created during the run that is live with a total of 500
    When <seconds> s have passed since its creation (official row time)
    Then a fine for street racing (Racing) of 0 is charged
    And the fine total is still 500

    Examples:
      | episode | seconds |
      | ep4     | 0.402   |
      | ep5     | 0.398   |
      | ep6     | 0.398   |

  # Evidence [OBSERVED, INFERRED]: OBSERVED - MRO TT020 ep5: Racing +0 at +0.398 (2978.282), the
  #   next Racing fine, +50, at +10.798 (2988.682), 10.4 s later; none between. INFERRED - the
  #   zero Racing fine counts for Racing's repeat limit of 10 s, the next offence report after the
  #   limit coming at 10.4 s (spec note 8, 11.15); ep4 and ep6 went into cooldown before 10.4 s
  #   had passed (+9.002, +10.199) and show no second Racing fine.
  @PUR-EVT-ACT-003
  Scenario: The zero Racing fine starts Racing's repeat limit
    Given a pursuit created during the run was charged a Racing fine of 0 at +0.398 s
    And the racer keeps racing and the pursuit stays in the chase
    When 10.798 s have passed since the creation
    Then a Racing fine of 50 is charged at +10.798 s
    And no Racing fine was charged between +0.398 s and +10.798 s

  # ----------------------------------------------------------------------------------------------
  # The event's own patrol cars
  # ----------------------------------------------------------------------------------------------

  # Evidence [TRACED, OBSERVED]: TRACED - EBX: the event's instance launcher (layer1 #26, #3) hands
  #   its cop data channel the CopSpawnPatrols #13, #34 and #53 only; the instance's own dispatch
  #   manager takes them; all three have AutoSpawn false; the spawn loop 0x144618160 places an
  #   AutoSpawn-false patrol only when its entry is forced (0x14461826a). Spec note 11.44, 11.50
  #   item 1. OBSERVED - MRO: each of the three patrol cops (6866, 7067, 7287) is created only
  #   after its patrol request (rows 152648, 154545, 156866); none before.
  @PUR-EVT-COP-001
  Scenario: The event's patrol cars do not appear by themselves
    Given the racer's game has sent no patrol request
    When the run goes on
    Then no police car is placed on any of the event's three patrols

  # Evidence [TRACED, OBSERVED]: TRACED - the patrol's message handler 0x14460dc60 walks the
  #   patrol's {dispatch manager, patrol index} list and calls 0x1446056e0, which sets the force
  #   byte of the manager's free-list entry {index, type 1} (0x1446057a1-0x1446057c5); the spawn
  #   loop 0x144618160 spawns a forced entry at the patrol's start sample (a random sample only
  #   with EnableRandomPatrolPositions, 0x14461821e; off here: EBX layer1 #49 false) and clears
  #   the byte (0x14461839d). Spec note 11.44, 11.50 items 1-2. OBSERVED - MRO: requests s6, s12,
  #   s7 method 0 at 2937.422, 2972.652, 3016.121 (race clock +25.039, +60.269, +103.738 s) name
  #   patrols #53, #34, #13; cop 6866 is created at 2937.585, 0.163 s after its request (row
  #   152657); the cops' first host poses are the patrols' first samples and their route goals
  #   name the patrols (TrafficGoal index 2, 1, 0; rows 152657, 154558, 156874).
  @PUR-EVT-COP-002
  Scenario Outline: A patrol request puts that patrol's police car at the patrol's start (<cop>)
    Given no police car of the patrol with route index <route> is alive
    When the racer's game sends the patrol request for that patrol
    Then one police car is placed at that patrol's first position, <start>
    And no police car is placed on the other two patrols

    Examples:
      | cop      | route | start                        |
      | cop 6866 | 2     | (1653.2, 281.2, -2698.8) m   |
      | cop 7067 | 1     | (2115.5, 319.7, -3522.7) m   |
      | cop 7287 | 0     | (2043.7, 252.4, -2767.4) m   |

  # Evidence [TRACED]: the spawn loop 0x144618160 skips its view test for a forced entry
  #   (0x144618332), as it skips the AutoSpawn test (0x14461826a) and the RequiredHeat test
  #   (0x144618351). Spec note 11.44. (An unrequested patrol is placed only at a sample 400 m or
  #   more from every player; that rule is the patrol-and-dispatch feature's.)
  @PUR-EVT-COP-003
  Scenario: A requested patrol car is placed even where the racer can see its start
    Given the patrol's first position is 300 m from the racer
    When the racer's game sends the patrol request for that patrol
    Then one police car is placed at the patrol's first position

  # Evidence [TRACED]: 0x1446056e0 looks for the patrol's entry on the dispatch manager's free
  #   list [dm+0x218, dm+0x220); the entry of a patrol whose cop lives is not on it, so nothing is
  #   forced. Spec note 11.50 item 2.
  @PUR-EVT-COP-004
  Scenario: A second request for a patrol whose car is still alive does nothing
    Given the police car of a patrol was placed by a patrol request and is still alive
    When the racer's game sends the patrol request for the same patrol again
    Then no second police car is placed on that patrol

  # Evidence [TRACED]: 0x1446056e0 takes the dispatch manager's WorldInstancing object
  #   ([dm+0x3b8]), looks the requester up in its instances (0x1446064d0 on [dm+0x378]) and forces
  #   the entry only when an instance holds the requester. Spec note 11.44, 11.50 item 2.
  @PUR-EVT-COP-005
  Scenario: A patrol request from a player who is not in the event does nothing
    Given a second player in free roam, not in the time trial
    When the second player's game sends a patrol request for one of the event's patrols
    Then no police car is placed on that patrol

  # Evidence [OBSERVED]: MRO row 152657 (2937.585): participant 6866 is created in the same row as
  #   its Actor 6867 and its LookForLawbreakersGoal 6870, with TrafficGoal(68, 5373, 2), catalog
  #   count 3; 7067 has TrafficGoal(68, 5373, 1) (row 154558) and 7287 TrafficGoal(68, 5373, 0)
  #   (row 156874). Spec note 11.8 item 2, 11.9, 11.50 item 1.
  @PUR-EVT-COP-006
  Scenario: A requested patrol car drives its own patrol route and looks for lawbreakers
    When a patrol request has placed the police car of the patrol with route index 2
    Then the car is given the route of patrol 2 of the event's 3 patrols (TrafficGoal)
    And the car is given the task of looking for lawbreakers (LookForLawbreakersGoal)

  # Evidence [OBSERVED]: MRO 2850-3060 s: no Cops sub-level bind (233 s12 m0) names 6866, 7067 or
  #   7287, while main-world police cars created in the same window are bound (7144 at 2989.782,
  #   7189 at 3000.081). Spec note 11.50 item 1.
  @PUR-EVT-COP-007
  Scenario: The event's patrol cars are not put on the district's police list
    When a patrol request has placed a police car of the event
    Then the car is not announced on the district's police list (no Cops sub-level bind)

  # Evidence [OBSERVED]: MRO: the client's sighting reports (Cops sub-level 233, s4 m0) name the
  #   patrol cop and the racer: [6866, 377] at 2940.820 (row 152834), [7067, 377] at 2977.553 (row
  #   154813), [7287, 377] at 3019.124 (row 157030); the pursuits are created 0.258, 0.331 and
  #   0.359 s later (2941.078, 2977.884, 3019.483 = race clock +28.695, +65.501, +107.100 s), and
  #   each pursuit's sight reports name that cop. Spec note 11.7, 11.50 item 3. That a sighting
  #   and an offence make a pursuit is the pursuit-start feature's rule.
  @PUR-EVT-COP-008
  Scenario Outline: A sighting by the event's patrol car starts the pursuit with that car as its cop (<episode>)
    Given the patrol request at race clock <request> s placed <cop>
    And the racer is committing an offence
    When the racer's game reports that <cop> sees the racer (sighting on the Cops list), <before> s before race clock <created> s
    Then a pursuit of the racer is created at race clock <created> s
    And <cop> is the pursuit's chasing cop

    Examples:
      | episode | request | cop      | before | created |
      | ep4     | 25.039  | cop 6866 | 0.258  | 28.695  |
      | ep5     | 60.269  | cop 7067 | 0.331  | 65.501  |
      | ep6     | 103.738 | cop 7287 | 0.359  | 107.100 |

  # ----------------------------------------------------------------------------------------------
  # Several pursuits in one run, and the end of the run
  # ----------------------------------------------------------------------------------------------

  # Evidence [OBSERVED]: MRO TT020: ep4 created 2941.078, escaped (code 3) at +29.004, deleted at
  #   +33.002 (2974.080); ep5 created 2977.884 with values [5, 5, 7] and only its own first
  #   offence (ExcessiveSpeeding 95), escaped at +30.998, deleted at +34.896 (3012.780); ep6
  #   created 3019.483 with values [5, 5, 7], escaped at +30.198, deleted at +34.097. Spec note 3,
  #   9, 11.50.
  @PUR-EVT-RUN-001
  Scenario: After a pursuit has ended, the next one in the same run starts afresh
    Given the run's first pursuit ended as escaped and was removed 3.804 s ago
    When a second pursuit is created in the same run for ExcessiveSpeeding with a fine of 95
    Then the second pursuit's heat is 5 with the range 5 to 7
    And its fine total starts at 95, with nothing carried over from the first pursuit

  # Evidence [OBSERVED]: MRO: TT020 ep6 goes into cooldown at 3029.682 (+10.199); the time
  #   trial's result is reported at 3041.280 (the story objective "EVENT: Obj02 Time trial"
  #   completes on it, row 158220); ep6 ends as escaped at 3049.681 (+30.198), 20.0 s after the
  #   cooldown began, and is deleted at +34.097. Spec note 1.9, 5, 9.
  @PUR-EVT-RUN-002
  Scenario: A pursuit cooling down when the time trial's result is reported still runs to its escape
    Given a pursuit created during the run went into cooldown at +10.199 s
    When the time trial's result is reported 11.598 s into the cooldown
    Then the pursuit is not ended by the result
    And the pursuit ends as escaped (outcome code 3) at +30.198 s, 20.0 s after the cooldown began

# Not specified here, for want of exact evidence (spec note 7, 11.44, 11.46, 11.50, 11.52-11.54):
#   - when the event adds the racer to its heat range and when it takes the racer out again: the
#     instance's group interface is traced (0x144630640 / 0x144630c10), who calls it with which
#     group is not; the three official creations are all between the time trial's creation and
#     its result;
#   - what decides whether the top-up to 500 travels in the pursuit's creation (ep4, ep6) or as a
#     fine 0.197 s later (ep5, created not yet live): not traced;
#   - which first offence the pursuit is created for (ep4: Speeding 50 at 102-104 mph, where the
#     free-roam rule would give ExcessiveSpeeding): not traced inside the event;
#   - heat 6 and 7 inside the event: never observed;
#   - a bust inside the event, a restart of the time trial during a pursuit, leaving the event
#     during a pursuit, and a pursuit still in the chase (not cooling down) when the run ends:
#     never observed, not traced;
#   - that an event cannot start while the racer is pursued (EBX instancegamemode
#     BlockIfInPursuitGameModeState): content only, not traced, never observed;
#   - whether a patrol can be requested again after its car has gone, and when a patrol car of the
#     event is removed: the free-list return is traced for the main world's dispatch manager only;
#   - an event patrol that spawns by itself (AutoSpawn true) or needs a heat: no event read has
#     one (Time Trial 020: 3, Sprint 016: 7, Sprint 024: 19, all AutoSpawn false, RequiredHeat 0);
#   - the delay between a patrol request and its car (0.163 s for cop 6866) as a rule;
#   - the rest of the event's private world (its own traffic, which main-world cars the racer in
#     the event still sees): not traced;
#   - the heat ranges of other story events (the drift trial starts at heat 5, the touge at 4 in
#     the long capture): their content is not read; Sprints 016, 024 and 032 have event patrols
#     whose use is not read;
#   - ep4's cooldown timer start (9.128 s after the creation's clock): not explained.
