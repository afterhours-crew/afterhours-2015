# Status: DRAFT (not approved)

Feature: Closing a pursuit

  # Server: crates/server/src/pursuit/session.rs::Session::end_row
  # Evidence [TRACED, OBSERVED]: when the last participant leaves, the host announces the end of the pursuit.
  @PUR-BST-END-003
  Scenario: Finishing the arrest clears the driver's pursuit
    Given the arresting officer has left and the driver is still viewing the results
    When the driver finishes the arrest results
    Then the pursuit has no chase or visibility target
    And the driver receives the pursuit-ended announcement before leaving the pursuit

  # Server: crates/server/src/pursuit/session.rs::Session::end_row
  # Evidence [TRACED, OBSERVED]: an empty participant set enters ShuttingDown and sends GameModeEntity::end.
  @PUR-WIRE-END-005
  Scenario: Leaving a closed pursuit removes it without a second announcement
    Given the driver has received the pursuit-ended announcement
    When the driver leaves that pursuit
    Then the pursuit is removed without another pursuit-ended announcement
