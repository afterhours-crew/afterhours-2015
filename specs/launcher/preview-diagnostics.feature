# Status: DRAFT (not approved)

Feature: Diagnose a tester session from bounded local records

  # Evidence [CONSTRUCTED]: A missing executable fails before the session directory exists.
  @LCH-DIA-001
  Scenario: A startup refusal leaves a bounded diagnostic outside the selected save
    Given a launch attempt fails an installation check before creating a session
    When the per-user diagnostics directory can be written safely
    Then the latest refusal records UTC, build identity, action, check and reason
    And the selected save and installation are left untouched

  # Evidence [CONSTRUCTED]: A prepared race can lose its owner during crash recovery.
  @LCH-DIA-002
  Scenario: Race transitions identify the result and the reason a race retired
    Given a player owns a race with a known event and phase
    When a finish is evaluated or its active race is retired
    Then the diagnostic identifies the event, participant, prior phase and outcome

  # Evidence [CONSTRUCTED]: A committed credit and a queued leaderboard row have separate owners.
  @LCH-DIA-003
  Scenario: Result publication is distinguishable from a durable reward
    Given a finishing event produces a reward and a leaderboard row
    When the reward commits and the leaderboard row is queued
    Then the records distinguish the credit batch and replay status from the queued score, time and position

  # Evidence [CONSTRUCTED]: A warning can rotate out of server.stderr.log while remaining on disk.
  @LCH-DIA-004
  Scenario: A long session reports the scope of its warning counts
    Given an older warning exists only in retained output
    When a tester inspects the session summary
    Then the tester can identify the scope of the counts and locate the retained diagnostics

  # Evidence [CONSTRUCTED]: Inspecting a non-database previously returned only a generic read error.
  @LCH-DIA-005
  Scenario: A save inspection reports a safe failure class
    Given a selected save is not a SQLite database
    When the launcher inspects it
    Then the failure identifies the operation and corruption class without changing the saved bytes

  # Evidence [CONSTRUCTED]: Server events and launcher receipts must remain machine readable.
  @LCH-DIA-006
  Scenario: An event keeps its identity across diagnostic destinations
    Given a producer supplies a typed event with a stable name and severity
    When emitted through tracing or serialized for a receipt
    Then both forms carry the same versioned event name, severity and typed fields

  # Evidence [CONSTRUCTED]: A stored phone invitation and its read flag survive a repeated request.
  @LCH-DIA-007
  Scenario: A story phone handoff identifies the selected invitation and the saved read state
    Given a story invitation selected for a participant and a later read request
    When the server schedules the work and receives the committed save
    Then its stage, message hash and observed saved state distinguish the offer from its read

  # Evidence [CONSTRUCTED]: An officer's set and clear can arrive between two escape samples.
  @LCH-DIA-008
  Scenario: A committed pursuit update records each visibility decision
    Given a driver's pursuit receives sight reports and a short spotter contact
    When the server commits the update
    Then each report records the driver, mode, world time, officer, report and decision in order
    And a clear identifies the null officer and a refusal includes its reason
