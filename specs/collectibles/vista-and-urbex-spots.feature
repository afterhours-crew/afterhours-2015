# Status: DRAFT (not approved)

Feature: Vista and urbex cinematics

  # Evidence [OBSERVED]: E1285 official vista creation, hold, sequence-stop and release; E1288 appendix 33.
  @COL-CIN-001
  Scenario: A vista sequence holds the car until the cinematic finishes
    Given the driver is at a vista with an available cinematic
    When the driver accepts the vista prompt
    Then the server launches its sequence and assigns a handbrake goal to the car
    And after the sequence stops and is acknowledged the server releases the car and eventually offers the vista again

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
