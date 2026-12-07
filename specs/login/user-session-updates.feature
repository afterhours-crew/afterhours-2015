# Status: APPROVED 2026-12-07 f2565efb01a6ca3f

Feature: User session updates and lookup

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 30722/8 updated the current session’s hardware flags; 30722/12 resolved that persona and returned not-found for an absent external user.
  @LOG-USR-001
  Scenario: Drivers can look up their updated hardware settings and find out when an external user is absent
    Given an authenticated local persona has an active session
    When the driver updates their hardware flags and looks up their own profile
    Then the profile includes the updated hardware flags
    When the driver looks up an external user who does not exist
    Then the server reports user not found and returns no identity

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 30722/20 acknowledged the current report before 30722/1 notified that driver of the accepted address.
  @LOG-USR-002
  Scenario: The initial network update acknowledges the request before reporting the current local session data
    Given the signed-in session is awaiting its first network report
    When the player submits that network report
    Then the response acknowledges the request before notifying the local persona of the updated network data
