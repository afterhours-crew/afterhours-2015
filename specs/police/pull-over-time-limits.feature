# Status: DRAFT (not approved)

Feature: Time to pull over before a police chase
  In a low-heat pursuit, the driver has 25 seconds to slow down. If the prompt appears,
  the driver can surrender until 30 seconds from the start of the pursuit.

  # Server: crates/server/src/pursuit/session.rs::Session::walk_mode
  # Evidence [TRACED]: the pursuit adds each update's duration while waiting or showing the prompt.
  @PUR-ACT-CLK-001
  Scenario Outline: Time to pull over keeps counting while <state>
    Given the driver has had 10 seconds to pull over and the prompt is <visibility>
    When one more pursuit update runs
    Then the time spent waiting increases by the duration of that update

    Examples:
      | state                   | visibility |
      | police wait for a stop  | hidden     |
      | the prompt is on screen | visible    |

  # Server: crates/server/src/pursuit.rs::Pursuit::prompt_now
  # Evidence [TRACED, OBSERVED]: the 25-second limit also appears in the Outlaw 02 bust recording.
  @PUR-ACT-CAP-001
  Scenario: Police start chasing a driver who keeps going
    Given the driver continues at 60 mph after police signal them to pull over
    When the pursuit clock reaches 25 seconds
    Then the chase starts without a pull-over prompt

  # Server: crates/server/src/pursuit.rs::Pursuit::prompt_now
  # Evidence [TRACED]: once the prompt is visible the total time limit is 30 seconds.
  @PUR-ACT-CAP-002
  Scenario: A stopped driver has until the 30-second limit to surrender
    Given the driver stops 2 seconds after police signal them to pull over
    And the driver stays stopped with the pull-over prompt visible
    When the pursuit clock reaches 30 seconds
    Then the prompt closes and the chase starts
