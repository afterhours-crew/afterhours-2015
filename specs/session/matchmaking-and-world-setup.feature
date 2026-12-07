# Status: APPROVED 2026-12-07 acfd7d2849c736af

Feature: AllDrive matchmaking and world setup

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 4/13 returned the generated matchmaking session under its original correlation and kept the same allocation on retry.
  @GM-MM-001
  Scenario: The matchmaking acknowledgement identifies the allocated session and retry keeps that allocation
    Given the signed-in driver has been admitted to a group for the selected matchmaking scenario
    When the group requests matchmaking for the local world
    Then the response identifies the allocated matchmaking session and external session name
    And after the acknowledgement is committed a retry uses the same allocation

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 4/20 supplied a one-driver world roster and the assigned host session.
  @GM-MM-002
  Scenario: World setup supplies the local player roster and the assigned host
    Given the server has the accepted driver, allocated world and assigned host
    When the server builds the world setup for that selection
    Then the world setup names the allocated game and contains only the accepted driver
    And the platform and dedicated host fields carry the assigned host session

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 4/12 delivered the accepted matchmaking session, user session and scenario once after acknowledgement.
  @GM-MM-003
  Scenario: Matchmaking progress is sent once for the admitted session
    Given the accepted matchmaking session has no published progress update
    When the server emits the progress update for that session
    Then the progress notification names the accepted matchmaking session, user session and scenario
    And after the write is committed a retry sends no duplicate progress notification
