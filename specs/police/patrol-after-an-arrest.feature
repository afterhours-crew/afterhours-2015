# Status: DRAFT (not approved)

Feature: Returning to patrol after an arrest

  # Server: crates/server/src/net/players/pursuits.rs::goal_steps
  # Evidence [OBSERVED]: the arresting officer releases the handbrake when the fine display ends.
  @PUR-BST-SEQ-005
  Scenario: The officer releases the handbrake when the fine display ends
    Given the arresting officer is holding the police car stationary
    When the server closes the fine display
    Then it releases the officer's handbrake in that update

  # Server: crates/world/src/replication/players/ai.rs::Players::set_ai_police_goals
  # Evidence [OBSERVED]: the released officer resumes patrol within one tenth of a second.
  @PUR-BST-SEQ-004
  Scenario: The arresting officer resumes patrol while the driver finishes the results
    Given the fine display has closed and the driver has yet to finish the results
    When a tenth of a second has passed
    Then the officer is patrolling and looking for other offences
