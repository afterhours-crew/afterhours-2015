# Status: APPROVED 2026-12-07 0878ac28b621f32c

Feature: Reading and changing the selected server from a front end

  # Evidence [OBSERVED]: E1127, live server API check on 2026-10-22;
  # server v0.5.0 launcher guide, Session API, status and profiles.
  @LCH-API-001
  Scenario: A front end can see the ready server before a game starts
    Given a server is serving and no game is running on it
    When a connected front end asks for session status
    Then the server reports ready

  # Evidence [OBSERVED]: Server v0.5.0 launcher guide, Session API; the integration
  # check saves 150 percent traffic and two rivals and reads the result from the terminal.
  @LCH-API-002
  Scenario: The terminal sees world settings saved through a connected front end
    Given the server is running in the selected data folder
    When a connected front end saves a traffic percentage and a roaming rival limit
    Then a terminal reading the world settings from that folder reports both saved values

  # Evidence [OBSERVED]: E1127, live server profile enquiry on 2026-10-22; server v0.5.0
  # launcher guide, Session API, profile; the integration check compares both complete records.
  @LCH-API-003
  Scenario: The front end reads the same selected driver as the terminal
    Given the running server has a selected saved driver
    When the front end and the terminal each request the selected driver's profile
    Then they receive the same driver profile
