# Status: APPROVED 2026-12-07 8cd7b64546a46b80

Feature: Reading driver profiles and past sessions from the terminal

  # Evidence [OBSERVED]: Server v0.5.0 launcher guide, Profiles; the launcher
  # command check reads a saved driver before and after listing that account.
  @LCH-PRF-001
  Scenario: Reading the selected driver preserves the save
    Given a saved driver is selected in the data folder
    When the player requests the selected driver's profile
    Then the profile shows that driver's saved name and bank balance
    And the saved driver data is unchanged

  # Evidence [OBSERVED]: Server v0.4.0 and v0.5.0 launcher profile contract;
  # the v0.5.0 profile check includes one active car, another garage car and two warehouse cars.
  @LCH-PRF-002
  Scenario: The profile distinguishes the active car from parked and stored cars
    Given the driver has an active car, another car in the garage and cars in the warehouse
    When the player reads the profile with the installed car information available
    Then it identifies the active car, the other garage car and the warehouse cars by location

  # Evidence [OBSERVED]: Server v0.5.0 launcher guide, Sessions; the launcher
  # command check reads a finished serving session with one warning.
  @LCH-PRF-003
  Scenario: A finished session can be looked up after it ends
    Given a finished serving session has recorded warnings
    When the player asks the terminal for session history
    Then the entry shows the action, final state, end time and recorded warning count
