# Status: DRAFT (not approved)

Feature: User session updates and lookup

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 30722/8 updated the current session’s hardware flags; 30722/12 resolved that persona and returned not-found for an absent external user.
  @LOG-USR-001
  Scenario: A session lookup returns the current driver data and an absent external user gets a not-found response
    Given an authenticated local persona has an active session
    When the driver updates hardware flags and looks up the current persona and an absent external user
    Then the self lookup includes the driver’s updated hardware flags
    And the absent lookup returns user-not-found without returning an identity

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 30722/20 acknowledged the current report before 30722/1 notified that driver of the accepted address.
  @LOG-USR-002
  Scenario: The initial network update acknowledges the request before reporting the current local session data
    Given the signed-in session is awaiting its first network report
    When the player submits that network report
    Then the response acknowledges the request before notifying the local persona of the updated network data
