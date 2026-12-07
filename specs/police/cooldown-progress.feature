# Status: DRAFT (not approved)

Feature: The cooldown bar

  # Server: crates/server/src/pursuit/host.rs::Host::host_frame
  # Evidence [TRACED, OBSERVED]: the cooldown divides time spent hidden by its duration. Recorded pursuits use all three lengths below.
  @PUR-HUD-CDP-001
  Scenario Outline: A longer cooldown fills the bar more slowly
    Given the racer is hidden in a <duration>-second cooldown
    When another thirtieth of a second of cooldown passes
    Then the bar advances by <points> percentage points, rounded to four decimal places

    Examples:
      | duration | points |
      | 10       | 0.3333 |
      | 15       | 0.2222 |
      | 20       | 0.1667 |

  # Server: crates/server/src/pursuit/session.rs::Session::run_walks
  # Evidence [TRACED, OBSERVED]: the recorded first readings include the checks completed between entering cooldown and sending its start.
  @PUR-HUD-CDP-002
  Scenario: The opening cooldown update shows time already spent hidden
    Given the racer has just entered a ten-second cooldown
    When the server sends the start after two thirtieths of a second of cooldown time
    Then the racer receives the timer and one bar reading showing 0.67 percent, rounded to two decimal places

  # Server: crates/server/src/net/players/pursuits.rs::PlayerListener::advance_pursuit
  # Evidence [OBSERVED]: the fifteen-second cooldown in the drag pursuit sent a reading every tenth of a second.
  @PUR-HUD-CDP-003
  Scenario: Each cooldown update shows how much closer the racer is to escaping
    Given the racer stays hidden during a fifteen-second cooldown
    When updates arrive a tenth of a second apart
    Then each update has one reading and the bar advances by two thirds of a percentage point

  # Server: crates/server/src/pursuit/session.rs::Session::run_walks
  # Evidence [TRACED, OBSERVED]: leaving cooldown resets the bar. All fourteen recorded escapes show zero with the outcome.
  @PUR-HUD-CDP-004
  Scenario: Escaping clears the cooldown bar
    Given the racer stays hidden until the cooldown runs out
    When the racer receives the escape result
    Then the bar resets to zero in that update
    And the racer never receives a full bar or a later cooldown reading

  # Server: crates/server/src/pursuit/session.rs::Session::run_walks
  # Evidence [TRACED, OBSERVED]: all four recorded returns to a chase clear the unfinished cooldown bar.
  @PUR-HUD-CDP-005
  Scenario: Being spotted clears an unfinished cooldown
    Given the racer has made progress toward escaping
    When police spot the racer and the chase resumes
    Then the chase update clears the bar to zero
    And the bar stays clear while the chase continues

  # Server: crates/server/src/pursuit/host.rs::Host::host_frame
  # Evidence [TRACED]: the cooldown adds its crash penalty before counting the next instant of progress and restarts the timer with the time remaining.
  @PUR-HUD-CDP-006
  Scenario: Crashing gives police fifteen more seconds to find the racer
    Given the racer has stayed hidden for two seconds of a ten-second cooldown
    When the racer's car crashes
    Then the timer restarts with 23 seconds left
    And the bar shows the time already spent hidden against the new 25-second cooldown
    And the racer escapes after the extended cooldown runs out

  # Server: crates/server/src/pursuit/host.rs::Host::host_frame
  # Evidence [TRACED]: the cooldown remembers whether the racer's car was crashed on the previous update.
  @PUR-HUD-CDP-007
  Scenario: A crash adds time once, and a second crash adds time again
    Given the racer's car has crashed during cooldown and the timer has restarted
    When the car stays crashed through more updates
    Then the timer keeps counting down without another penalty
    When the car recovers and crashes again
    Then the remaining time increases by another fifteen seconds
