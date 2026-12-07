# Status: APPROVED 2026-12-07 ad2a982e2f08f3a6

Feature: Leaving the world

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. E1026 observed leave, player removal and group renewal. A repeated 4/22 received only the original operation acknowledgement.
  @GM-DEP-001
  Scenario: Leaving the world removes the driver once even if the request is repeated
    Given the driver belongs to the current world game
    When the driver sends a leave request
    Then the server acknowledges the leave and announces the removed driver and world game
    When the leave batch is committed and the player repeats the request
    Then the driver remains removed and the retry receives only its acknowledgement

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. The disconnected 4/29 mesh and the 4/7 attribute clear acknowledged the current world and group after departure.
  @GM-DEP-002
  Scenario: After departure, the group can clear its world and the driver can report the disconnection
    Given the server has finished removing the driver from the world
    When the group clears its departed world association
    Then the server acknowledges the change and notifies the group once
    When another group asks to clear that association
    Then the server refuses the other group's request
    When the driver reports disconnecting from the departed world
    Then the server acknowledges the disconnection without sending a second notification
