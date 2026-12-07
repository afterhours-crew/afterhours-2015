# Status: APPROVED 2026-12-07 1488f68f8339fafd
# Shipped emulator regression. Line references are to docs/CAR-OWNERSHIP.md at v0.3.0, unchanged through v0.5.0.
# E936–E940 and E942–E943 are the 2026-10-18 local garage and warehouse acceptance receipts.
# OBSERVED records the named local run on the supported NFS16 client (92aa6ff4). The release guides carry the results forward.
# CONSTRUCTED identifies a shipped local rule.
# Live coverage used five named models. The 54-offer comparison in lines 96–99 covered stock construction.

Feature: Buying, selecting and selling cars

  # Evidence [OBSERVED]: Lines 9–15, 75–82. E938 purchase and free-slot check. E935 had a saved purchase but failed its display check.
  @GAR-OWN-001
  Scenario: A purchase fills a free secondary slot for the listed price
    Given the garage has a free secondary slot and the player can afford the car
    When the player confirms the purchase
    Then the new stock car appears in a free slot
    And the balance falls by its purchase price

  # Evidence [OBSERVED]: Lines 17–20, 80–85. E937 car-specific edits and E940 independent restart and selection audit.
  @GAR-OWN-002
  Scenario: Switching cars preserves each car’s equipment and appearance
    Given the garage has restarted with the previously selected car active
    When the player selects the customized MX-5 in a secondary slot
    Then the MX-5 becomes active with its own green finish, installed air filter and tuning
    And the previously active car takes the vacated slot with its own equipment

  # Evidence [OBSERVED]: Lines 24–29, 75–80. E938 successful sale and display removal, following the failed E937 display check.
  @GAR-OWN-003
  Scenario: Selling a secondary car frees its slot and credits only the car price
    Given the secondary car owns installed parts and purchased spares
    When the player sells that car
    Then its display disappears and the slot can be used for a new purchase
    And the player receives the stored sale price with no extra refund for those parts
    And the sold car and its parts are gone while account-owned wraps remain

  # Evidence [OBSERVED]: Lines 9–15, 75–82. E938 full garage and E940 independent restart.
  @GAR-OWN-004
  Scenario: A full five-car garage offers no sixth purchase
    Given the active car and four secondary cars fill the garage
    When the player looks for another car to buy
    Then there is no sixth purchase available

  # Evidence [CONSTRUCTED]: Lines 9–15, 47–51 and 68–72. Shipped duplicate-model and same-connection receipt rules, verified by portable transactions.
  @GAR-OWN-005
  Scenario: A second purchase and a repeated request have different effects
    Given the player has bought a model that permits multiple copies
    When that successful request is immediately repeated on the same connection before any newer request
    Then the player still owns one copy and has paid once
    When the player makes a new purchase of that model with sufficient cash and space
    Then the player owns two distinct cars and pays for the second copy

  # Evidence [CONSTRUCTED]: Lines 9–15, 24–26 and 68–70. Shipped garage restrictions, verified by portable transactions.
  @GAR-OWN-006
  Scenario: Buying a one-per-account car a second time preserves the garage and cash
    Given the player already owns a car whose offer permits just one
    When the player tries to buy the same offer again
    Then the balance and the owned cars stay the same

  # Evidence [CONSTRUCTED]: Lines 9–15 and 68–72. Portable purchase transaction compares the complete saved state below the asking price.
  @GAR-OWN-007
  Scenario: An unaffordable car stays unpurchased
    Given the garage has a free slot but the player has less than the car’s listed price
    When the player tries to buy that car
    Then the balance, free slot and owned cars stay the same
