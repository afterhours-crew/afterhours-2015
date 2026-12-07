# Status: APPROVED 2026-12-07 26941807ce9c5768

Feature: Entering the world session

  # Evidence [CONSTRUCTED]: The world session test polls before and after the acknowledgement, decodes the server frame and checks later polls.
  @SES-ENT-001
  Scenario: The first player enters only after their creation is acknowledged
    Given the world link is established and the player's creation is pending
    When the client acknowledges creation of its own player
    Then the host signals first-player entry once for that session
