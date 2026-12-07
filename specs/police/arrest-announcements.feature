# Status: DRAFT (not approved)

Feature: Police loudhailer during an arrest

  # Server: crates/server/src/pursuit/session.rs::Session::arrest_announcements
  # Evidence [TRACED, OBSERVED]: the escape state checks the previous and current arrest meter. Three recorded arrests carry this warning.
  @PUR-HUD-LHE-004
  Scenario: The closest pursuing officer warns the racer as the arrest meter passes 60 percent
    Given two officers are pursuing a stationary racer and an idle patrol is closer than either
    When the arrest meter rises past 60 percent
    Then the racer hears one warning from the closer pursuing officer
    And the warning can sound again if the meter falls below 60 percent and rises past it again

  # Server: crates/server/src/pursuit/session.rs::Session::arrest_announcements
  # Evidence [TRACED, OBSERVED]: both recorded busts carry the announcement and name a pursuing officer.
  @PUR-HUD-LHE-005
  Scenario: The closest pursuing officer announces the bust
    Given two officers are arresting the racer
    When the arrest meter fills
    Then the racer hears the closest pursuing officer announce the bust as the arrest completes
    And the announcement plays once
