# Status: APPROVED 2026-12-07 8c140e610db7a168
# OBSERVED identifies a recorded player run. Release references identify the release history of that behavior.

Feature: Using and refilling nitrous during a drive

  # Evidence [OBSERVED]: E931 owner-driven nitrous input check and docs/SCORING.md at v0.3.0–v0.5.0; E933 recorded a full burn.
  @VEH-NOS-001
  Scenario: A full burn empties the tank and release lets it refill
    Given the car has an equipped, full nitrous tank in free roam
    When the driver holds nitrous until the tank is empty
    Then the car’s remaining nitrous fraction reaches zero
    When the driver releases nitrous and continues driving
    Then the tank refills and another burn consumes fuel again

  # Evidence [OBSERVED]: E931 owner-driven input and saved movement audit, with taps accepted in docs/SCORING.md at v0.3.0–v0.5.0.
  @VEH-NOS-002
  Scenario: Brief presses give separate bursts
    Given the car has nitrous available in free roam
    When the driver makes successive short presses and releases of the nitrous control
    Then each press starts a burst and each release ends that burst
