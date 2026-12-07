# Status: DRAFT (not approved)

Feature: Roadblocks during a pursuit

  # Server: crates/server/src/pursuit/roadblocks.rs::Manager::frame
  # Evidence [TRACED]: each eligible site uses the same sequence of roadblock chances across pursuits.
  @PUR-RBL-ROLL-004
  Scenario: An earlier driver's approach can change when police block the next driver's road
    Given police leave the first roadblock site clear during an earlier pursuit
    And police later block a second site in that pursuit
    When the next driver approaches the first site at heat 6
    Then police can deploy there sooner if the earlier driver was facing that site

  # Server: crates/server/src/pursuit/roadblocks.rs::Manager::frame
  # Evidence [TRACED]: the manager keeps its random sequence across pursuits and draws even at zero chance.
  @PUR-RBL-ROLL-005
  Scenario: A quiet chase can affect when the same driver encounters a roadblock in a later chase
    Given a solo driver passes a possible roadblock at heat 4, before police can deploy that type
    Then the road stays clear and the driver receives no roadblock fine
    When the same driver enters another pursuit at heat 6 and approaches that site
    Then police can block the road sooner than if the driver had missed the site during the earlier chase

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

  # Server: crates/server/src/pursuit/roadblocks.rs::Manager::queue_removal
  # Evidence [TRACED]: once the manager queues a removal, the first removal condition stays in effect.
  @PUR-RBL-REM-007
  Scenario: A collision leaves a pending roadblock clearance waiting for nearby cars
    Given the police are waiting for nearby cars to leave before clearing a roadblock
    When a player hits the roadblock and stays beside it for more than 15 seconds
    Then the roadblock stays in place until the last nearby car moves away

  # Server: crates/server/src/pursuit/roadblocks.rs::Manager::reserve_route
  # Evidence [TRACED, OBSERVED]: a race reserves crossings on the roads between checkpoints and on the approach.
  @PUR-RBL-ROUTE-001
  Scenario: Police keep a race course and its approach clear of new roadblocks
    Given a race follows the road around a bend
    When the driver enters the race
    Then police reserve the roadblocks on the approach and along the course
    And a roadblock off the course stays available for deployment

  # Server: crates/server/src/pursuit/roadblocks.rs::Manager::release_route
  # Evidence [TRACED]: each race holds its own reservation until it ends.
  @PUR-RBL-ROUTE-002
  Scenario: A road shared by two races stays clear until both races end
    Given two races use the same roadblock site
    When the first race ends
    Then police still cannot deploy a roadblock there
    And the site becomes available again when the second race ends

  # Server: crates/server/src/pursuit/roadblocks.rs::Manager::frame_with
  # Evidence [TRACED]: reserving a deployed roadblock requests timed clearance and keeps its site reserved.
  @PUR-RBL-ROUTE-003
  Scenario: A race clears a deployed roadblock even when a car stays nearby
    Given a roadblock is deployed and a car is waiting beside it
    When a race starts on that road
    Then the roadblock stays until the 15-second clearance period has passed
    And police keep the site clear for the rest of the race
