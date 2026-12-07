# Status: APPROVED 2026-12-07 112bfed946e51fcd

Feature: Offer story videos at their unlocked locations

  # Evidence [OBSERVED]: E1026 and E1288 Manu Easy, Style FMV01 and Outlaw FMV01. Both maintained client scripts send VideoSkipped and VideoFinished; only the interval differs, so the server contract uses the completion reports.
  @FMV-LOC-001
  Scenario: Accepting the Diner story prompt plays Style FMV01 and returns the driver to free roam after completion
    Given reading the Style invitation has opened its Diner video mission
    When the driver enters the Diner marker and accepts the prompt
    Then the server starts Style FMV01 after its intro sequence
    When the client reports the video ending after a short or long playback
    Then the server removes the trigger, finishes the outro and returns the driver to free roam
