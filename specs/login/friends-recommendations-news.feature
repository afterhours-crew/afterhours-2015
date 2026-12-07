# Status: APPROVED 2026-12-07 8b14bba36e8740fd

Feature: Friends, follows, recommendations, news and community wraps

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 2050/26, 2050/70 and 2050/76 supplied explicit empty local recommendation, recent and random player results.
  @LOG-SOC-001
  Scenario: A solo account receives empty recommendations and history when it has no eligible local players
    Given the local account has an empty recent history and an empty recommendation list
    When the driver asks for friend recommendations, recent players and a random player
    Then the three replies return the empty results for those queries

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 2050/74 returned the recorded unavailable-news error for the supported locale.
  @LOG-SOC-002
  Scenario: The supported news query returns the unavailable-feed error
    Given the game requests the supported locale without a debug date
    When the server answers the local menu news request
    Then the correlated response reports unavailable news and carries no feed entries

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 25/6 returned the current persona’s friend and follow lists with zero members.
  @LOG-SOC-003
  Scenario: A local driver’s friend and follow lists contain no other players
    Given the local session has a single signed-in persona
    When the driver requests the friend and follow lists
    Then each reply identifies the requested list and its owner and contains no members

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 2052/23 returned an empty community-wrap result for the current persona.
  @LOG-SOC-004
  Scenario: The local community-wrap shelf returns no shared designs
    Given the signed-in driver has no community wrap records available
    When the driver requests their local community wrap list
    Then the reply identifies the request and reports zero shared designs
    And asking again returns the same empty list

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 2050/21 returned the empty local SpeedWall recommendation collections for the current persona.
  @LOG-SOC-005
  Scenario: A local profile with no recommendation data returns empty SpeedWall collections
    Given the local connection has no recommended speed-wall entries
    When the signed-in driver requests the local recommendations
    Then the response contains the empty recommendation collections for that request
