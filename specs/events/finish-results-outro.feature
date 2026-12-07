# Status: APPROVED 2026-12-07 46421cfd42f3d748

Feature: Hand the player's car over during the race outro

  # Evidence [OBSERVED]: E1282 server logs for both opening Amy races on dd364dc.
  # Assignment and release were recorded at both finishes. How the car looked on
  # the rewards screen was still awaiting the owner's visual check.
  @EVT-FIN-001
  Scenario: The server releases the outro's driving instructions at the end of the sequence
    Given the active road race defines driving and speed-limit instructions for its outro
    When the player finishes the race and the results sequence begins
    Then the player's car receives both instructions with the speed limit defined by the outro
    When the outro ends
    Then the car is released from both instructions
