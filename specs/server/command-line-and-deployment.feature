# Status: DRAFT (not approved)

Feature: Starting a local server deployment

  # Evidence [CONSTRUCTED]: November 2 release inventory, control routes and local deployment. The deployment parser requires bootstrap, authentication, group and world policies.
  @SRV-CLI-001
  Scenario: Startup requires four local service settings and rejects replay options
    Given an operator is starting a local server
    When any one of the bootstrap, authentication, group or world settings is missing
    Then the server refuses to start
    When all four settings are present but the operator supplies a replay option
    Then the server also refuses to start with that option
