# Status: APPROVED 2026-12-07 657723f9a0f3c180

Feature: Leave a race or resume it after a crash

  # Evidence [OBSERVED]: E1288 records an owned leave in Time Trial 027 after its first checkpoint. The server event departure tests exercise the release and final acknowledgement.
  @EVT-QUIT-001
  Scenario: A driver who leaves a solo time trial releases the event without earning a finish award
    Given the driver is racing a solo time trial
    When the driver requests to leave before the finish
    Then the server removes the event on the driver’s leave acknowledgement and does not award a finish

  # Evidence [OBSERVED]: Event crash recovery and last grounded route sample verified in the November 2 event inventory.
  @EVT-QUIT-002
  Scenario: Recovering a crashed racer preserves the race, opponents and checkpoint progress
    Given a driver is racing with opponents on a checkpoint route
    When the server receives a crash after a grounded position and a later airborne position
    Then the server resets the car to its last grounded route position
    And the driver keeps their checkpoint progress, race and opponents without receiving a finish award

  # Evidence [OBSERVED]: E1288 MRO run 4 enters the DNF state 79.998 seconds after the last progress. The test drives the installed Touge 014 narrative timeout.
  @EVT-QUIT-003
  Scenario: Eighty seconds without checkpoint progress ends the active touge as a DNF
    Given the driver crosses a checkpoint during an active touge
    When the driver goes eighty seconds without another checkpoint
    Then the server ends the attempt through the DNF state without a finish award
