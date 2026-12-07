# Status: APPROVED 2026-12-07 3b4e276bb1a4213a
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Speed and Outlaw REP on the road

  # Evidence [OBSERVED]: E918's October 17 drive recorded fourteen Speed banks on 35 and 55 mph roads. E917 and the executable example use ten seconds at 30 m/s (about 67 mph) on a 35 mph road. The installed road query requires more than the speed margin and scoring delay.
  @REP-SPD-001
  Scenario Outline: Staying above the posted limit by more than the scoring margin for longer than the scoring delay earns Speed REP
    Given the driver is in free roam on a road with a posted limit of <limit> mph
    When the driver holds <speed> mph for <seconds> seconds and then banks the driving score
    Then the driver's saved Speed REP <result>

    Examples:
      | limit | speed | seconds | result         |
      | 35    | 27    | 10      | stays the same |
      | 35    | 67    | 10      | increases      |
      | 55    | 134   | 10      | increases      |

  # Evidence [OBSERVED]: E918 October 17 owner drive attributed four Outlaw banks to wrong-way driving or destruction; it did not separate the points per action.
  # E917 independently reproduced the wrong-way award against the installed rules.
  # Open: E918 does not establish how much Outlaw REP an isolated roadside smash earns.
  @REP-SPD-002
  Scenario: Sustained wrong-way driving earns Outlaw REP
    Given the driver is in free roam on a road with a defined traffic direction and a posted limit of 55 mph
    When the driver banks a run of more than 75 metres against traffic above 20 mph
    Then the driver earns Outlaw REP when their speed also meets the award threshold of 1.5 times the posted limit
    And a shorter run or a run below that award speed earns no wrong-way REP
