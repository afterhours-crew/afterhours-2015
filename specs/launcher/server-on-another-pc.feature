# Status: DRAFT (not approved)

Feature: Playing against a selected network server

  # Evidence [OBSERVED]: E1122 and E1125, 2026-10-21 remote-server relay check;
  # E1128, 2026-10-23 server picker check. Both roles ran on one Windows PC.
  @LCH-RLY-001
  Scenario: Playing through the relay reaches the selected network server's world
    Given the game and a separate server session are on the same Windows PC
    And the player has selected that server at its network address
    When the player starts the game through the relay and chooses to leave the garage
    Then the game reaches free roam on the selected server

  # Evidence [OBSERVED]: E1122 and E1125, 2026-10-21 remote-server relay check:
  # played through the relay, gained REP, recorded the gain on the server only.
  @LCH-RLY-002
  Scenario: REP earned on the selected server belongs to its save
    Given the selected network server has a different save from the local launcher
    When the player earns REP in free roam through the relay
    Then the server's saved REP increases and the local driver's save stays unchanged

  # A physically separate playing PC and server PC remained unverified in E1128.
