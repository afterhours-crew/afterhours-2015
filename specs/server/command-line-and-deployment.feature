# Status: DRAFT (not approved)

Feature: Start the server with an owned local deployment

  # Evidence [CONSTRUCTED]: November 2 release inventory, control routes and local deployment. The deployment parser requires bootstrap, authentication, group and world policies.
  @SRV-CLI-001
  Scenario: Starting a deployment requires its owned service configuration
    Given an operator configures a local server deployment
    When a required service configuration is absent or a replay option is supplied
    Then startup rejects the arguments
