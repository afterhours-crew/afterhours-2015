# Status: APPROVED 2026-12-07 f746e911a39b0775

Feature: World session handshake

  # Evidence [CONSTRUCTED]: The host handshake decodes a request, emits its token and host index, and records the confirmed link cursors.
  @WLD-HSK-001
  Scenario: A confirmed handshake establishes the negotiated session
    Given the client requests a world session
    When the host responds and the client confirms the negotiated token and index
    Then the host establishes the link for that client using the negotiated session values

  # Evidence [CONSTRUCTED]: The handshake test compares both replies byte for byte.
  @WLD-HSK-002
  Scenario: Retrying a pending join returns the same reply
    Given the host has already answered a client's world-session request
    When the same request arrives again before confirmation
    Then the host repeats its original reply
