# Status: APPROVED 2026-12-07 3a558301242f0c11

Feature: Pre-login configuration

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 9/7 supplied the configured service/latency endpoints, 9/2 returned server time, and 9/1 supplied the local identity configuration.
  @LOG-PRE-001
  Scenario: Startup returns this server’s local endpoints, configuration and time
    Given the connection is new and uses the configured local service
    When the supported game asks for pre-authentication, a ping and client identity configuration
    Then the startup reply names the configured local record service and latency endpoint
    And the ping returns the server time and configuration identifies the local client
