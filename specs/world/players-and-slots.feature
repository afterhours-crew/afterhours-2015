# Status: APPROVED 2026-12-07 ec3f08458645aacf

Feature: Player objects and runtime slots

  # Evidence [CONSTRUCTED]: The player registry compares two independent connections and their object records, then checks the repeated creation and full snapshot.
  @WLD-PLR-001
  Scenario: A repeated creation request keeps the existing player object
    Given two owned connections create their players in one world
    When one requests the same player again
    Then the existing two player objects retain their separate identities
    And the duplicate request emits no new creation

  # Evidence [CONSTRUCTED]: The runtime-index test exercises nonconsecutive connections, a second local slot and a conflicting allocation.
  @WLD-PLR-002
  Scenario: The primary player slot follows the connection index
    Given each connection requests its primary player slot
    When the world assigns the runtime indices
    Then each primary slot receives its connection number less one
    And an index reserved by another local slot cannot be allocated twice
