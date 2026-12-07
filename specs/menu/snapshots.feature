# Status: DRAFT (not approved)

Feature: Reserve a post-race snapshot

  # Evidence [OBSERVED]: E1282 on dd364dc answered the allocation request after both
  # Amy finishes. The later upload failed; this evidence covers allocation only.
  @MNU-KBK-001
  Scenario: The game receives an allocation reply after a race finish
    Given the player has finished one of the two opening Amy races
    When the game requests a pending post-race snapshot for the event
    Then the server answers the request with a snapshot identifier for that event
