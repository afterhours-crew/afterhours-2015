# Time attack: the speed-wall time and the live best-lap board

Proposed for the owner's approval as additions to the DRAFT
`specs/events/time-attack.feature` after `EVT-TAK-003`. That file is unchanged.

Labels: OBSERVED (capture, row), READ (installed asset or file), INFERRED, CONSTRUCTED.

## 1. The speed wall records the best lap (TAK-WALL-001)

Reason: the server sent the whole 180,000 ms race timer to the Speedwall and stored it in
the wall's best row, so a time attack's wall always showed 3:00.000 and never improved.

Evidence:

- OBSERVED, official Amy Medium after the narrative `TimeAttack_014_NAR`: registry 93 at row
  85850 names the standard event 3837778086 with time 24934 ms and position 1. The result
  analysis created at row 85283 presents the same 24934 as field 24, the winner's own best
  lap (the final first-slot value of the tracking's board, section 2).
- OBSERVED, official E1288 amy-medium wall for `timeattack_014`: Time 25,203 -> 24,934 ->
  24,823 over three attempts, the best laps (research vault, post-Amy takeover appendix 39).
- READ: `SpeedWall_TimeAttack` has the layout TimeRepPosition, like a circuit wall.
- A driver without a completed lap: no official sample. The server keeps the race time
  there (open).

```gherkin
  @TAK-WALL-001
  Scenario: A time attack's speed wall records the driver's best lap
    Given the driver finishes a story or ordinary time attack with a best completed lap
    When its timer runs out and the result is handed to the Speedwall
    Then the Speedwall progress names the standard event with the best lap as its time
    And the stored wall row keeps the fastest of those best laps over the attempts
    And the 180 second event timer is never recorded as a wall time
```

## 2. The live best-lap board on the result tracking (TAK-BOARD-001)

Reason: the server created the tracking with every value unset and sent no board update,
so the in-race best-lap standings stayed empty.

Evidence (OBSERVED, official Amy Medium flow 9, tracking 6478; research scratch
`timeattack-014/check_finish.py`, 0.041 s on the retained rows):

- The creation at row 75383 sets the sorter-query indices (fields 11-13) to 1, 2 and 3 and
  the tracking's field 4 to 0; the three queries (fields 8-10, selectors 4-6) start empty.
- 14 host updates follow, each `[6478, participant]` method 0 with a 32-bit lap in ms on one
  query: the human's first slot 30516 -> 26929 -> 25976 -> 24934; the final slots 24934,
  29667 and 32732 of four entrants (three displayed). Each update follows a lap that
  changed a slot's holder or value.
- Row 79373, one sample: a lap that reorders two slots sends slot 3 before slot 2.
- No tie and no update for an unchanged slot were observed; equal laps keeping the first
  holder is INFERRED.

```gherkin
  @TAK-BOARD-001
  Scenario: The time attack's tracking shows the three best laps while racing
    Given the driver has started a time attack against opponents
    When the countdown frame creates the result tracking
    Then its three best-lap slots start empty with their indices 1, 2 and 3
    When a racer completes a lap that changes who holds a slot or its lap
    Then in that frame each changed slot names its racer and best lap, the lower slot first
    And a lap that changes no slot sends nothing
```

## 3. The player's split and best lap on the result tracking (TAK-HUD-001)

Reason: the server sent the board slots but never changed the tracking's own fields, so
the in-race split (ahead or behind the fastest lap) and the personal best stayed empty.

Evidence (OBSERVED, official Amy Medium flow 9, narrative `TimeAttack_014_NAR`, tracking
6478, and flow 18, ordinary `TimeAttack_014`; research scratch `timeattack-map/check_splits.py`
and `board-official{9,18}.json`, 0.037 s): every one of the 50 and 55 tracking state updates
before the results is reproduced by this rule.

- Each accepted crossing of the player carries the waypoint, the lap and the race clock in
  seconds (the game mode's component 6 method 2). Elapsed = truncate((crossing s - lap start
  s) x 1000) ms; the first lap starts at 0 s.
- In the frame of each crossing the tracking's field 4 = elapsed at that waypoint in the
  player's fastest completed lap - elapsed now. Before the first completed lap the
  reference is 2^31 ms (first sample: 2147479522 at 4,126 ms).
- A strictly faster completed lap replaces the reference before publishing, so its field 4
  is 0, and fields 5 and 14 carry the lap (narrative 30516, 26929, 25976, 24934; ordinary
  27758, 25999, 24903, 24823).
- Fields 2 and 6 become 1 at the first completed lap (both captures are first places).
- Ruled out: the previous lap as the reference (ordinary lap 5 waypoint 0 would give
  +1,697 ms; the wire has -31).
- Open: no official repeat of an unchanged value (the server sends only changed fields,
  INFERRED from replication); the lower-place display; a lapless player.

```gherkin
  @TAK-HUD-001
  Scenario: The time attack shows the split against the fastest lap and the personal best
    Given the driver races a story or ordinary time attack
    When the driver passes a checkpoint before completing a lap
    Then in that frame the tracking's split is 2^31 ms less the time since the lap started
    When the driver completes a first lap
    Then in that frame the first-lap flags are 1, the best lap is that lap and the split is 0
    When the driver later passes a checkpoint
    Then the split is that checkpoint's time in the fastest completed lap less the time now
    And a faster completed lap becomes the new best and the reference, with a split of 0
```
