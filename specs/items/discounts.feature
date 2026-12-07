# Status: APPROVED 2026-12-07 e25596668078535f

Feature: Saved discount records in inventory

  # Evidence [TRACED]: E343 timed-discount item layout and E462 static catalog. The normal inventory reply carries saved per-instance fields.
  @ITM-DSC-001
  Scenario: Reloading an inventory preserves a timed discount's terms
    Given a saved timed discount has its own percentage, dates and applicable item and tag identifiers
    When the server answers the account's inventory load request
    Then the returned discount has the same percentage, dates and eligible item and tag lists
