# Status: DRAFT (not approved)
# Open events is a local Afterhours setting, not official game behaviour. Off, the default, is the original game.

Feature: Open every ordinary event from the saved settings

  # Evidence [CONSTRUCTED, TRACED]: Project-defined setting `open_events` in settings.json, requested 2026-12-15 for
  # careers whose story cannot reach its later chapters yet. Installed availability of all 234 event variants: an
  # ordinary event's unlock notification holds for "REP level within the event's range, or its story mission complete";
  # every authored range reads RepValuesTable.RepLevel, with maximum 99 and minimum 0 to 50, or 999 for the 16 events
  # no REP level unlocks. Open events answers those ranges as met and changes no other condition.
  @EVT-OPEN-001
  Scenario: With open events on, an event above the driver's REP level is offered
    Given an ordinary event unlocks at a REP level the driver has not reached
    And open events is on
    When the driver is in free roam and drives into the event's start area
    Then the server switches the event's unlock notification on for that driver
    And the server creates the start prompt for that driver

  # Evidence [CONSTRUCTED, TRACED]: The same constructed driver and event as EVT-OPEN-001 with the setting off: the
  # authored rule alone decides, as in the original game (installed unlock notification as above).
  @EVT-OPEN-002
  Scenario: With open events off, an event above the driver's REP level stays locked
    Given an ordinary event unlocks at a REP level the driver has not reached
    And open events is off
    When the driver is in free roam and drives into the event's start area
    Then the server leaves the event's unlock notification off for that driver
    And the server creates no start prompt

  # Evidence [CONSTRUCTED, TRACED]: Installed sprint_race_007 and sprint_race_007_nar: the ordinary event's
  # mission-switch notification leaves the driver out while the story mission is open and its invitation read, and the
  # story variant's notifications hold in that time. Open events answers no mission condition, so the switch is unchanged.
  @EVT-OPEN-003
  Scenario: Open events never offers an ordinary event while its story version is open
    Given open events is on
    And the story version of an ordinary event is open for the driver
    When the driver is in free roam
    Then the server offers the story version to that driver
    And the server does not offer the ordinary event to that driver

  # Evidence [CONSTRUCTED]: The setting travels with the traffic and rival amounts: the running server reads the saved
  # settings file when it changes and each session applies the new value on its next pass (AI-LIM-001 and AI-LIM-002
  # describe that path for the amounts).
  @EVT-OPEN-004
  Scenario: Switching open events during a drive changes what the session offers
    Given a driver in free roam below an ordinary event's REP level with open events off
    When open events is switched on while the session runs
    Then the server switches the event's unlock notification on for that driver
    When open events is switched off again
    Then the server switches the event's unlock notification off for that driver
    And the event's start prompt can no longer start a race

  # Evidence [CONSTRUCTED]: Launcher contract for the new key: the saved settings file is the one the server reads,
  # and a session's server is started with the saved values.
  @EVT-OPEN-005
  Scenario: The launcher saves open events and starts later sessions with it
    Given the saved settings have open events off
    When the player saves open events on
    Then the settings file holds open events on beside the saved traffic and rival amounts
    And a later session starts its server with open events on

  # Evidence [TRACED, CONSTRUCTED]: Installed availability evaluated for a constructed driver: REP level 0, no story
  # mission open or complete, Prestige mode off, in free roam. Off, no ordinary event's unlock notification holds
  # (the lowest authored minimum is REP level 1); on, all 99 hold. Whether the game then draws each event on its map
  # and offers its start is observed in the game, not here.
  @EVT-OPEN-006
  Scenario: With open events on, every ordinary event of the installed game is unlocked for a new career
    Given the installed game's events and a driver at REP level 0 with no story mission open or complete
    When the server evaluates which events that driver may start in free roam with open events off
    Then no ordinary event is offered
    When the server evaluates the same driver with open events on
    Then every ordinary event of the installed game is offered
    And no story or Prestige variant is offered
