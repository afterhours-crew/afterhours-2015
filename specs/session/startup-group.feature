# Status: APPROVED 2026-12-07 d07c09c4536403b7

Feature: Local one-driver group lifecycle

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. The 4/1 setup named a single member and administrator. The 4/3 initialization completed the matchmaking handoff.
  @GM-GRP-001
  Scenario: A new group contains its signed-in driver and becomes ready for matchmaking after initialization
    Given a signed-in local driver has no initialized group
    When the driver creates a private group
    Then the setup names that driver as the sole member and administrator of the private group
    When the server commits group creation, mesh connection and finalization
    Then matchmaking stays unavailable until the initialization reply is committed
    And the matchmaking context identifies the same group and driver

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. E1026 observed a renewed group following the world session. The renewal reply assigned a fresh group identifier.
  @GM-GRP-002
  Scenario: A renewed group gets a fresh identity for the same driver
    Given the driver has an initialized group associated with a completed world session
    When the server starts group renewal and receives the new create request for that world
    Then the reply identifies a new group with the same driver as sole member
    And finishing its initialization makes the new group ready for matchmaking
