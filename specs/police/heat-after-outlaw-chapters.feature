# Status: DRAFT (not approved)

Feature: Police heat after Outlaw chapters

  # Server: crates/server/src/net/players/pursuits.rs::PlayerListener::completed_outlaw_threads
  # Evidence [OBSERVED]: completing the first chapter raises the limit in the original free-roam pursuits.
  @PUR-HEAT-CAP-001
  Scenario Outline: Completing the first Outlaw chapter raises the heat limit
    Given the driver has completed <chapters> Outlaw chapters
    When the police start a new pursuit in free roam
    Then police heat can range from zero to <maximum>

    Examples:
      | chapters | maximum |
      | 0        | 4       |
      | 1        | 8       |

  # Server: crates/server/src/pursuit.rs::free_roam_range
  # Evidence [INFERRED]: the installed chapter completion links and heat settings specify the later limits.
  @PUR-HEAT-CAP-002
  Scenario Outline: Finishing the third Outlaw chapter unlocks the highest heat limit
    Given the driver has completed <chapters> Outlaw chapters
    When the police start a new pursuit in free roam
    Then police heat can range from zero to <maximum>

    Examples:
      | chapters | maximum |
      | 2        | 8       |
      | 3        | 15      |
      | 4        | 15      |
      | 5        | 15      |
