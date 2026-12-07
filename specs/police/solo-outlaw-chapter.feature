# Status: DRAFT (not approved)

Feature: Finishing the first Outlaw chapter alone

  # Server: crates/server/src/progression/pursuits.rs::Content::pursuit_reports
  # Evidence [TRACED, OBSERVED]: The chapter checks the driver's own pursuit results, invitations and Diner meeting.
  @PUR-OBJ-SOLO-001
  Scenario: A solo driver can finish Outlaw 01 and unlock Outlaw 02
    Given a driver is alone in the world with Outlaw 01 unfinished
    When the driver earns at least $750 in fines during a pursuit
    And reads the next invitation and escapes a chase lasting at least two minutes
    And reads the next invitation and escapes with at least $2,500 in fines
    Then the driver receives an invitation to the Diner
    When the driver accepts the invitation and finishes the meeting
    Then the driver's saved career shows Outlaw 01 complete
    And the first pursuit objective in Outlaw 02 is available to that driver
