# Status: APPROVED 2026-12-07 e83eae53ba10a234

Feature: Playing against a selected network server

  # Evidence [OBSERVED]: E1122 and E1125, 2026-10-21 remote-server relay check;
  # E1128, 2026-10-23 server picker check. Both roles ran on one Windows PC.
  @LCH-RLY-001
  Scenario: The local relay forwards each service to the selected network server
    Given the player selected a network server with separate redirector and launcher-services endpoints
    When clients send requests to both addresses advertised by the local relay
    Then each request and response passes through the matching service on the selected server

  # Evidence [OBSERVED]: E1122 and E1125, 2026-10-21 remote-server relay check:
  # played through the relay, gained REP, recorded the gain on the server only.
  @LCH-RLY-002
  Scenario: REP earned on the selected server belongs to its save
    Given the selected server's career and the local career are stored separately
    When the selected server processes free-roam driving that earns REP
    Then the server's saved REP increases and the local driver's save stays unchanged

  # A physically separate playing PC and server PC remained unverified in E1128.
