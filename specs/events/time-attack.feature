# Status: DRAFT (not approved)

Feature: Lap a time attack until its timer runs out

  # Evidence [OBSERVED]: the official Amy Medium career capture (flow 9, decoded for issue #409 round 37; research scratch timeattack-014 official-attempts.json) names the story event Gameplay/GameModes/TimeAttack_014_NAR on host root 6413 (row 74661) with event record 2089716292, and the ordinary TimeAttack_014 on a fresh root 8111 (row 89324) with record 3837778086, the same mode class. The installed content (READ) gives both variants the timeattackgamemode, eight checkpoints, seven declared laps and a 180 s EventTime, and binds the reward channels gameplay/timeattackrewards and the event REP channel.
  @EVT-TAK-001
  Scenario: The story and the ordinary time attack can both be started, each under its own record
    Given the installation holds the story time attack of Amy's Build 02 and its ordinary version
    When the server prepares the events it offers
    Then both time attacks are offered with a start prompt as time attacks
    And the story version and the ordinary version keep separate event records

  # Evidence [OBSERVED]: the same capture, flow 9: the result tracking logic of root 6413 is created at row 75383 (1,493.224 s), in the frame where the countdown starts; the result analysis logic and the awards selector are created at row 85283 (1,673.230 s), 180.006 s later, in the frame that deletes the tracking, leave, driving-style and restart logics. The installed mode has no finish-line transition: its Waypoints state leaves for the outro on its timer.
  @EVT-TAK-002
  Scenario: The time attack ends for everyone when its timer runs out, not at the end of the route
    Given the driver has started a time attack whose EventTime is 180 seconds
    And the driver keeps passing checkpoints over several laps
    When 180 seconds have passed since the countdown frame that created the result tracking
    Then in that frame the server ends the time attack and presents its results and awards
    And driving all declared laps before then does not end it early
    And a driver who passes no checkpoint for the authored 80 seconds leaves the time attack as not finished

  # Evidence [INFERRED]: the capture shows one timed finish and no placement row; the result analysis logic's sort is not traced yet. A decision was made to place by best completed lap until that trace exists: the fastest lap places first, a driver without a completed lap after every driver with one, equal laps in join order. Opponents that already left are not placed again but still count among the participants for the placement tiers.
  @EVT-TAK-003
  Scenario: At the timer every driver still racing is placed by their best completed lap
    Given the driver and the opponents have each driven laps of a time attack
    When its timer runs out
    Then the driver with the fastest completed lap places first
    And a driver who completed no lap places after every driver who did
    And the payout follows the placement tiers of the time attack's reward channel
