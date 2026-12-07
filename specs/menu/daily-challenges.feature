# Status: APPROVED 2026-12-07 a7bf5d71b23beb84

Feature: Daily challenges for the local driver

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 2054/1 used the configured period and its saved challenge progress, obtained flags and history.
  @MNU-CHL-001
  Scenario: The menu reads the configured period and existing progress without awarding a challenge
    Given the driver has saved challenge progress for two different days
    When the driver reads the daily challenge for each configured period
    Then each reply contains its own period’s progress and obtained reward flag
    And the reads leave the saved history and inventory unchanged
