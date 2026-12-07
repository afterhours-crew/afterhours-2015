# Status: APPROVED 2026-12-07 0e29467258b79242

Feature: Connection validation, readiness and attributes

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. The 4/29 host-mesh report waited for synchronization, then produced the acknowledgement, 4/116 and 4/30 in order.
  @GM-RDY-001
  Scenario: World join completion waits for reliable synchronization and successful delivery
    Given the local world connection has not yet supplied its synchronization proof
    When the connected player requests the host mesh before that proof arrives
    Then the server retains the request without announcing a completed join
    When the matching synchronization proof arrives
    Then the server acknowledges the request, announces the connected player and sends join completion for that player
    And the server enables the group's world link once, after it finishes sending all three messages

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 4/11 preceded acknowledgement of the first self-mesh report; the repeated report received only an acknowledgement.
  @GM-RDY-002
  Scenario: An established world connection validates the player’s self-mesh only once
    Given self-mesh validation has not yet been published
    When the player reports the current self-mesh connection
    Then the server sends the connection validation followed by a correlated acknowledgement
    And after publication another self-mesh report receives only an acknowledgement

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 4/7 and 4/80 reported the accepted group/world association, and retry preserved it.
  @GM-RDY-003
  Scenario: A ready connection associates its group with the world and reports the change once
    Given the ready group has no published world association
    When the player submits the world game identifier for the group
    Then the server acknowledges the request and reports that world identifier for the group
    And a repeat after the complete write receives only the acknowledgement
