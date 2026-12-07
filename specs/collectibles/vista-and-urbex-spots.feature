# Status: APPROVED 2026-12-07 4db3610134f32eab

Feature: Vista and urbex cinematics

  # Evidence [OBSERVED]: E1285 official vista creation, hold, sequence-stop and release; E1288 appendix 33.
  @COL-CIN-001
  Scenario: A vista sequence holds the car until the cinematic finishes
    Given the driver is at a vista with an available cinematic
    When the driver accepts the vista prompt
    Then the server starts the cinematic and instructs the car to hold its handbrake
    When the cinematic stops and the game acknowledges its end
    Then the server releases the car from the handbrake hold
    And once the cinematic is cleared, a driver still at the vista at low speed can receive the prompt again

  # Evidence [OBSERVED]: E1285 vista and urbex offers, two-second result delay, and repeat visits.
  @COL-CIN-002
  Scenario Outline: An accepted scenic spot commits once and stays available to revisit
    Given a driver slows down at an uncollected <family> spot
    When the driver accepts the offered cinematic and its two-second result delay expires
    Then one completion is committed for that spot
    And the driver can accept the same scenic spot after its cinematic ends

    Examples:
      | family |
      | vista  |
      | urbex  |
