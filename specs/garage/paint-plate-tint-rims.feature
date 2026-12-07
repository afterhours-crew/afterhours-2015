# Status: DRAFT (not approved)
# Shipped emulator regression. Line references are to docs/GARAGE-UPGRADES.md at v0.3.0, unchanged through v0.5.0.
# E882 is the dated research record '2026-10-14 - Garage upgrade persistence'.
# OBSERVED records the named local run on the supported NFS16 client (92aa6ff4). The release guides carry the results forward.
# CONSTRUCTED identifies a shipped local rule.
# The standalone plate save is a local compatibility rule. The original host’s internal save timing was not established.

Feature: Body paint, plate text, window tint and rim finish

  # Evidence [OBSERVED]: Lines 116–127. E882 live71/72 used green primary and yellow secondary paint. The yellow lip was indistinct outdoors at night.
  @GAR-APP-001
  Scenario: A tire change keeps the rim finish and size
    Given the player has saved distinct primary and secondary rim colors and a custom front rim size
    When the player replaces the front tire with an owned stock tire
    Then the front rim retains both colors and its selected size after garage return and restart
    And the rear rim retains its saved finish and the balance stays the same

  # Evidence [OBSERVED]: Lines 227–246. E882 live287/312, restarted tint slider screenshot 01.
  @GAR-APP-002
  Scenario: A committed tint setting survives restart
    Given the player has changed the window tint
    When the player confirms the change and restarts the game and server
    Then the tint slider shows the saved setting

  # Evidence [OBSERVED]: Lines 235–250. E882 live348/352 corrected plate edit, independent save and restart.
  @GAR-APP-003
  Scenario: Accepting plate text saves it before leaving for another editor
    Given the player has typed new plate text
    When the player accepts the text and opens another part editor
    Then the accepted text stays on the car in free roam, on garage return and after restart

  # Evidence [CONSTRUCTED]: Lines 239–248. Shipped isolated plate save, verified by the accepted-plate and pending-preview regression.
  @GAR-APP-004
  Scenario: Accepting a plate leaves an unrelated preview cancelable
    Given the player has a saved finish and an uncommitted appearance change
    When the player accepts new plate text and then cancels the appearance change
    Then the plate keeps its new text while the appearance returns to its saved setting

  # Evidence [OBSERVED]: Lines 244–252. E882 live778 plate-dialog screenshots 48/49, 2026-10-15 20:36 UTC.
  @GAR-APP-005
  Scenario: Discarding a plate-text draft keeps the previous text
    Given the player has changed the text in the plate dialog without accepting it
    When the player cancels the dialog and reopens it
    Then the editor shows the previously saved text

  # Evidence [CONSTRUCTED]: CAR-OWNERSHIP.md lines 17–22. E936 demonstrated selection and a preview only; the discard-on-switch rule comes from the shipped contract.
  @GAR-APP-006
  Scenario: Switching cars discards unsaved appearance changes
    Given the player previews a different appearance on the active car
    When the player switches to another car without saving and then returns
    Then the first car shows its previously saved appearance
    And the second car keeps its own appearance
