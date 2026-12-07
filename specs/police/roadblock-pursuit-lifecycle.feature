# Status: DRAFT (not approved)

Feature: Roadblocks during a pursuit

  # Server: crates/server/src/pursuit/roadblocks.rs::Manager::frame_with
  # Evidence [TRACED, INFERRED]: the manager skips empty updates and preserves the remaining scan time.
  @PUR-RBL-REC-006
  Scenario: Roadblock checks pause while nobody has a car in the session
    Given a deployed roadblock is waiting to be removed
    And nobody in the session has a car
    When two seconds pass
    Then the roadblock stays in place and nobody is fined
    And the next roadblock check resumes with the time it had left

  # Server: crates/server/src/pursuit/roadblocks.rs::Manager::cooldown
  # Evidence [TRACED]: entering cooldown suspends deployment checks for the chased racer.
  @PUR-RBL-ROLL-008
  Scenario: Police stop deploying new roadblocks for a racer in cooldown
    Given a roadblock is ready to deploy 300 metres ahead of a pursued racer
    When the racer enters cooldown
    Then the next roadblock check leaves that roadblock put away for this racer
    And the next random draw stays available for another pursued racer

  # Server: crates/server/src/pursuit/roadblocks.rs::Manager::record
  # Evidence [TRACED]: a re-spot reactivates the existing roadblock record and its fine history.
  @PUR-RBL-ROLL-010
  Scenario: Police can deploy roadblocks again when they spot the racer in cooldown
    Given the racer was fined for a roadblock before entering cooldown
    And that roadblock has since been cleared
    When the police spot the racer again and redeploy the same roadblock
    Then the roadblock returns without a second deployment fine
