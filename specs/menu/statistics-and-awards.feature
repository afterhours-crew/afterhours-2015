# Status: APPROVED 2026-12-07 c932a36cd996b38b

Feature: Menu statistics and awards

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 2050/71 projected activity and race records, REP and driving totals from that driver’s saved account.
  @MNU-AWD-001
  Scenario: The profile response reflects the saved driver’s race, activity, REP and driving records
    Given the driver has saved an activity, race attempts, REP and accumulated driving statistics
    When the local driver requests statistics and awards
    Then the response includes the account’s REP level, distance, play time, earned cash, collected activity and race attempts
    And reading the profile leaves the saved account unchanged

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 7/4 returned the same definition for two accounts; 7/16 and the 7/50 notification supplied their current values.
  @MNU-AWD-002
  Scenario: Stat definitions stay stable while the reported REP level and score follow the current account
    Given two driver snapshots have different saved REP scores and levels
    When the drivers request the same stat definition and their own current values
    Then the two definition replies agree and each driver receives their own REP score and level
