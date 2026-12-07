# Status: APPROVED 2026-12-07 4de8a1cec65605d4

Feature: Offer tutorial prompts to the eligible driver

  # Evidence [OBSERVED]: E1026 and the E1250 follow-up recorded tutorial accept and removal during the prologue. The server persists the seen tutorial on that account before removing the prompt.
  @TUT-PRM-001
  Scenario: An accepted tutorial stays seen across sessions
    Given a driver has an active unseen tutorial
    When the driver accepts that tutorial
    Then the tutorial remains active until the account records it as seen
    When the seen state is committed and a new session opens with that account
    Then the server withdraws the accepted prompt and restores its seen state without offering it again

  # Evidence [OBSERVED]: E1026 and the October 27 prologue replay identify return-launch delays of 40 and 90 seconds and a five-second gate after the return objective completes.
  @TUT-PRM-002
  Scenario: The prologue uses its authored tutorial delays
    Given the driver has not seen the timed prologue tutorials
    When the return drive starts
    Then the phone-messages tutorial becomes eligible after 40 seconds and the access-phone tutorial after 90 seconds
    When the driver completes the prologue return objective
    Then the nine completion-gated tutorials become eligible five seconds after completion

  # Evidence [OBSERVED]: The installed accelerate tutorial and E1026's prologue trace (146.119 s) distinguish completion from its reminder.
  @TUT-PRM-003
  Scenario Outline: The acceleration tutorial checks how far the driver has travelled
    Given the unseen acceleration tutorial is active and the driver reaches 20 metres
    When its 20-second timer expires with <distance> total metres driven
    Then the server <outcome>

    Examples:
      | distance | outcome |
      | 199 | sends the acceleration prompt once |
      | 200 | requests a seen-state commit without sending a prompt |

  # Evidence [OBSERVED]: E1026 and the October 27 prologue replay tie the Club and garage reminders to their launch and active objective.
  @TUT-PRM-004
  Scenario Outline: A destination reminder is eligible only during its prologue objective
    Given the driver has not seen the <destination> reminder and that objective is inactive
    When the server observes the destination objective launch
    Then the reminder still waits for the objective to be active
    When the objective becomes active
    Then the reminder is eligible for this driver
    When that objective completes
    Then its reminder stops being eligible

    Examples:
      | destination |
      | Club |
      | garage |
