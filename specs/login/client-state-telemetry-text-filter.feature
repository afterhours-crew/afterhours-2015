# Status: APPROVED 2026-12-07 e1d7402d1889aa77

Feature: Client state, telemetry report, text filter

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 9/20 preserved ordered valid texts and flagged invalid text in the same request.
  @LOG-UTL-001
  Scenario: The local text filter accepts valid text in order and identifies invalid entries
    Given a request contains distinct valid strings, a duplicate, and an invalid control character
    When the server handles the batch with its local text filter
    Then valid strings and duplicates keep their order and the invalid entry is flagged with no returned text

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 4/171 acknowledged the local connection’s sample without a response payload.
  @LOG-UTL-002
  Scenario: A local telemetry report is acknowledged against its connection
    Given this connection has no accepted telemetry reports
    When the driver submits a local network sample
    Then the server sends an empty acknowledgement and keeps the sample for that game and its local and remote connections

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 9/28 returned an empty acknowledgement with the current request correlation.
  @LOG-UTL-003
  Scenario: Menu state reports receive a correlated acknowledgement
    Given a menu-state report is ready on the local connection
    When the server accepts the menu-state report
    Then the acknowledgement matches the request and carries no response body
