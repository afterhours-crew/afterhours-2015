# Status: DRAFT (not approved)

Feature: Showing the local driver picture in the game

  # Evidence [CONSTRUCTED]: The desktop launcher's profile supplies a square PNG.
  # The SDK QueryImage response carries ImageId, Width, Height and ResourcePath.
  @LCH-AVT-001
  Scenario: The local game reads the active account's picture
    Given the launcher has supplied a 256 by 256 PNG for the active account
    When the game on the same PC reads its driver profile
    Then the profile advertises the account's avatar ID
    When the game requests that image ID
    Then it receives the picture's pixel dimensions and a local path that opens the PNG
    And a request for another account's image returns an empty collection

  # Evidence [CONSTRUCTED]: The launcher removes its exported PNG on a preset selection.
  # The socket edge reads the supplied path on connection and limits it to same-PC peers.
  @LCH-AVT-002
  Scenario: The default portrait applies when the local picture is unavailable
    Given the local server is running
    When the game connects after the supplied picture was removed
    Then the profile advertises no avatar and a picture request returns an empty collection
    And a missing or invalid thumbnail is never returned as a picture
    And a client on another PC never receives the host's local picture path
