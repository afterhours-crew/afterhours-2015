# Status: APPROVED 2026-12-07 128732bed8db12e9

Feature: Seeing the selected server's world on the desktop map

  # Evidence [OBSERVED]: E1128, 2026-10-23 server picker check, step 11: map tiles
  # displayed after the connection to the selected server was corrected.
  @LCH-MAP-001
  Scenario: A player following a server can open its map
    Given the desktop launcher is following a reachable server with map images available
    When the player opens Map
    Then the map displays the world's tiles from that server

  # Evidence [OBSERVED]: Server v0.5.0 launcher guide, Map feed, describes an empty
  # world list; the desktop v0.5.0 map clears its markers when no world is running.
  @LCH-MAP-002
  Scenario: A world that has closed leaves no vehicle markers on the map
    Given vehicle markers from the selected server are visible
    When the map receives an update showing that no world is running
    Then the old vehicle markers disappear

  # Evidence [OBSERVED]: Desktop launcher v0.5.0 map-feed examples, markers for
  # one driver, one traffic car and one rival; server v0.5.0 launcher guide, Map feed.
  @LCH-MAP-003
  Scenario: The map distinguishes the driver's car, traffic and rivals
    Given the selected server reports drivers, traffic and rivals in free roam
    When the player views the live map with all vehicle layers enabled
    Then each vehicle has a marker at its reported position with its own category
