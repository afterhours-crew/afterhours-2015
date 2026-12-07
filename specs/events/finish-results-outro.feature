# Status: DRAFT (not approved)

Feature: Hand the player's car over during the race outro

  # Evidence [OBSERVED]: E1282 server logs for both opening Amy races on dd364dc.
  # Assignment and release were recorded at both finishes. How the car looked on
  # the rewards screen was still awaiting the owner's visual check.
  @EVT-FIN-001
  Scenario: The server releases the outro's driving instructions at the end of the sequence
    Given the player reaches the finish of one of Amy's first two races
    When the results sequence begins
    Then the server assigns the authored driving and speed-limit instructions to the player's car
    And releases those instructions when the outro ends
