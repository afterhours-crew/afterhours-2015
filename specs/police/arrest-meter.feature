# Status: DRAFT (not approved)

Feature: The arrest meter

  # Server: crates/server/src/pursuit/bust.rs::Meter::walk
  # Evidence [OBSERVED]: MRO pursuit 2 sends 41 successive meter readings, normally three checks apart.
  @PUR-HUD-MTR-001
  Scenario: The arrest meter fills steadily while one officer holds the racer
    Given one officer is arresting a stationary racer
    When a tenth of a second passes between updates while the meter is filling
    Then the racer receives one new meter reading, 2.5 percentage points above the last

  # Server: crates/server/src/pursuit/session.rs::Session::walk_mode
  # Evidence [OBSERVED]: MRO pursuits 2 and 3 both have an arrest attempt whose first reading is 0.0167.
  @PUR-HUD-MTR-002
  Scenario: The first meter reading includes the time already spent under arrest
    Given the arrest meter is empty when one officer reaches a stationary racer
    When the first update arrives after one fifteenth of a second of arrest time
    Then the racer receives one reading showing the meter 1.67 percent full, rounded to two decimal places

  # Server: crates/server/src/net/players/pursuits.rs::PlayerListener::advance_pursuit
  # Evidence [OBSERVED]: MRO pursuit 3 drops from 0.0414 to zero alongside the end-of-attempt signal.
  @PUR-HUD-MTR-003
  Scenario: The racer sees the meter empty when the arrest attempt ends
    Given the last officer has backed away and the meter still shows some progress
    When the arrest meter drains completely
    Then the racer receives a zero reading with the end of the arrest attempt
    And later updates leave the empty meter alone

  # Server: crates/server/src/net/players/pursuits.rs::PlayerListener::advance_pursuit
  # Evidence [OBSERVED]: MRO pursuit 2 sends 1.0 with the bust and no later reading.
  @PUR-HUD-MTR-004
  Scenario: The racer sees a full meter with the bust
    Given one officer is holding a stationary racer and the arrest meter is nearly full
    When the meter fills and the racer is busted
    Then the bust update shows the meter at exactly 100 percent
    And the racer receives no further meter readings before the pursuit closes

  # Server: crates/world/src/session.rs::Host::queue_replication_output
  # Evidence [OBSERVED]: All 41 arrest readings in MRO pursuit 2 share their update with car motion. Eight also carry the map.
  @PUR-HUD-MTR-005
  Scenario: Waiting for a world update keeps the pursuit meters current
    Given the server has an update waiting for a racer in pursuit
    When the car moves and the pursuit meters change before the update goes out
    Then the same update carries the latest car position and the latest reading of each meter
    And full and empty readings keep their place in the sequence of pursuit events
