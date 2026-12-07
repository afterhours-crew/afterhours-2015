# Status: DRAFT (not approved)

Feature: Escaping after smashing two roadblocks for the Outlaw

  # Server: crates/server/src/progression/pursuits.rs::Content::pursuit_reports
  # Evidence [OBSERVED, TRACED]: The original driver completed this objective by escaping with two roadblock smashes. The chapter counts the pursuit’s roadblock-smash offences.
  @PUR-OBJ-RBL-001
  Scenario: Escaping after smashing two roadblocks completes the objective
    Given the driver has read the invitation for the active Outlaw 02 roadblock objective
    And the driver smashes two roadblocks in one pursuit
    When the driver escapes the police
    Then the driver’s saved career shows the roadblock objective completed

  # Server: crates/server/src/net/players/pursuits.rs::PlayerListener::report_pursuit
  # Evidence [INFERRED]: The installed Outlaw 02 chapter keeps the completion gate closed below two smashes.
  @PUR-OBJ-RBL-002
  Scenario: Escaping after smashing one roadblock leaves the objective active
    Given the driver has read the invitation for the active Outlaw 02 roadblock objective
    And the driver smashes one roadblock in one pursuit
    When the driver escapes the police
    Then the driver’s saved career shows the roadblock objective still active and incomplete

  # Server: crates/server/src/progression/pursuits.rs::Content::pursuit_reports
  # Evidence [INFERRED]: The installed chapter opens the gate both at two smashes and above two.
  @PUR-OBJ-RBL-003
  Scenario: Escaping after smashing three roadblocks completes the objective
    Given the driver has read the invitation for the active Outlaw 02 roadblock objective
    And the driver smashes three roadblocks in one pursuit
    When the driver escapes the police
    Then the driver’s saved career shows the roadblock objective completed

  # Server: crates/server/src/net/players/pursuits.rs::PlayerListener::report_pursuit
  # Evidence [OBSERVED, INFERRED]: The original driver kept the objective after an arrest. The installed chapter requires an escape even when the smash count has reached two.
  @PUR-OBJ-RBL-004
  Scenario: Getting arrested after smashing two roadblocks leaves the objective active
    Given the driver has read the invitation for the active Outlaw 02 roadblock objective
    And the driver smashes two roadblocks in one pursuit
    When police arrest the driver
    Then the driver’s saved career shows the roadblock objective still active and incomplete
