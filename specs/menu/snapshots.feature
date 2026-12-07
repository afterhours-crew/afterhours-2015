# Status: APPROVED 2026-12-07 960024255b84303f

Feature: Reserve a post-race snapshot

  # Evidence [OBSERVED]: E1282 on dd364dc answered the allocation request after both
  # Amy finishes. The later upload failed; this evidence covers allocation only.
  @MNU-KBK-001
  Scenario: Each post-race snapshot receives its own identifier
    Given the game has a local session for the driver
    When the game requests a pending post-race snapshot with a record name
    Then the reply contains a new snapshot identifier and the record name supplied by the game
