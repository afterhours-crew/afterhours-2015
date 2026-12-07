# Status: APPROVED 2026-12-07 204aa18664d208de

Feature: Keep a roaming rival on the map across changes of driving authority

  # Evidence [OBSERVED]: November 2 rival population inventory and native director hand-over distances of 790 m and 800 m.
  @RIV-DEL-001
  Scenario: The same rival moves between host navigation and a nearby delegated car
    Given a host-driven rival is on the map outside delegation range
    When a driver comes within 790 metres of the rival
    Then the driver gets a moving car for that same rival and its map location follows the car
    When the car moves beyond 800 metres from the driver
    Then the host continues the same rival along the road from the last reported car position
