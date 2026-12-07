# Status: APPROVED 2026-12-07 c5e45e2ad062f6cc
# Release evidence and current server functions for each scenario are linked in specs/evidence/scenario-sources.md.
# E882 is the dated research record '2026-10-14 - Garage upgrade persistence'.
# OBSERVED records the named local run on the supported NFS16 client (92aa6ff4). The release guides carry the results forward.
# CONSTRUCTED identifies a shipped local rule.
# The standalone plate save is a local compatibility rule. The original host’s internal save timing was not established.

Feature: Body paint, plate text, window tint and rim finish

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live71/72 used green primary and yellow secondary paint. The yellow lip was indistinct outdoors at night.
  @GAR-APP-001
  Scenario: A tire change keeps the rim finish and size
    Given the player has saved distinct primary and secondary rim colors and a custom front rim size
    When the player replaces the front tire with an owned stock tire
    Then the reloaded front rim retains both colors and its selected size
    And the rear rim retains its saved finish and the balance stays the same

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live287/312, restarted tint slider screenshot 01.
  @GAR-APP-002
  Scenario: Saved window tint survives reopening the garage
    Given the player has changed the window tint
    When the player saves the tint and reopens the garage
    Then the car has the exact tint the player selected

  # Evidence [OBSERVED]: Garage Upgrades v0.3.0. E882 live348/352 corrected plate edit, independent save and restart.
  @GAR-APP-003
  Scenario: A later equipment edit preserves accepted plate text
    Given the car has saved plate text and the player chooses different text
    When the server accepts the new plate text and the player saves another appearance change
    Then the reloaded car’s plate still has the text the player chose

  # Evidence [CONSTRUCTED]: Garage Upgrades v0.3.0. Shipped isolated plate save, verified by the accepted-plate and pending-preview regression.
  @GAR-APP-004
  Scenario: Accepting a plate leaves an unrelated preview cancelable
    Given the player has a saved finish and an uncommitted appearance change
    When the player accepts new plate text and then cancels the appearance change
    Then the plate keeps its new text while the appearance returns to its saved setting

  # Evidence [CONSTRUCTED]: Car Ownership v0.3.0. E936 demonstrated selection and a preview only; the discard-on-switch rule comes from the shipped contract.
  @GAR-APP-006
  Scenario: Switching cars discards unsaved appearance changes
    Given the player previews a different appearance on the active car
    When the player switches to another car without saving and then returns
    Then the first car retains its saved appearance
    And the second car keeps its own appearance
