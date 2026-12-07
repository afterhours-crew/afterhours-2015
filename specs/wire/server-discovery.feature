# Status: APPROVED 2026-12-07 97f8ede3328f2324

Feature: Find the control server

  # Evidence [CONSTRUCTED]: November 2 release inventory, control routes and local deployment. Discovery address tests cover loopback and LAN hosting.
  @NET-RDR-001
  Scenario: Discovery returns the configured address and port
    Given the server has a concrete IPv4 listen address and control port
    When it builds a discovery response
    Then the response advertises that same address and port

  # Evidence [CONSTRUCTED]: November 2 release inventory, control routes and local deployment. The redirector's request eligibility contract covers the Windows retail client.
  @NET-RDR-002
  Scenario: Only supported clients qualify for discovery
    Given the redirector receives a server discovery request
    When the request identifies another platform or a trial client
    Then the request is ineligible for a server address
