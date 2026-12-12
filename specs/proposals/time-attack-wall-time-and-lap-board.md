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
