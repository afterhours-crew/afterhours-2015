# Status: APPROVED 2026-12-07 2837f2816842a2e1
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Earning and combining REP while driving

  # Evidence [OBSERVED]: E931 final owner observation on October 18, preserved in docs/SCORING.md at v0.3.0–v0.5.0.
  @REP-LIVE-001
  Scenario: Overlapping driving awards increase the banked chain multiplier
    Given the driver has started a qualifying Speed chain and has yet to bank it
    When the driver earns airtime during that chain and then banks the awards
    Then the combined Speed and Style bank is greater than the sum of those awards earned separately

  # Evidence [OBSERVED]: E933 October 18, Perfect Nitrous 100 REP was shown and the saved total rose by 100. The account began one point below level 61.
  # The installed scoring graph values the nitrous used. A full burn pays 100, 160 or 240 base REP for the 5-, 8- or 12-unit tank respectively.
  @REP-LIVE-002
  Scenario: A full uninterrupted nitrous burn earns Perfect Nitrous REP
    Given the driver has a full nitrous tank and no other REP award in the chain
    When the driver uses the full tank in one uninterrupted burn
    Then the server awards the Perfect Nitrous REP for that tank's full capacity
    And banking the isolated award raises the player's saved REP total by the same amount

  # Evidence [OBSERVED]: E918 October 17 owner saw the purple 0–60 popup and the run recorded Build REP credits from the car's acceleration and top speed.
  @REP-LIVE-003
  Scenario: Meeting the car’s 0–60 time credits Build REP
    Given the driver is at a standstill in free roam in a car with a 0–60 acceleration target
    When the driver accelerates through 60 mph within the car's 0–60 target
    Then the driving award increases the driver's saved Build REP

  # Evidence [OBSERVED]: E982 October 19 owner drive with traffic and roaming rivals. The owner saw the matching-speed Crew popup; the other car's identity was unrecorded.
  @REP-LIVE-004
  Scenario: Matching an eligible car’s speed credits Crew REP
    Given the player encounters another car eligible for matching-speed scoring in solo free roam
    When the player drives alongside another car at matching speed
    Then the matching-speed award credits the driver's saved Crew REP
