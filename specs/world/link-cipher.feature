# Status: APPROVED 2026-12-07 6da0bb09225cd46f

Feature: Starting an authenticated world link

  # Evidence [CONSTRUCTED]: The link responder checks the authentication tag, the peer index and the initial sync envelope in separate examples.
  @WLD-LINK-001
  Scenario: World link setup requires an authentic initial sync for this peer
    Given the server is waiting for the first sync on a world link
    When it receives a corrupted sync, a sync addressed to another peer, or a regular application message
    Then it refuses to establish the link
