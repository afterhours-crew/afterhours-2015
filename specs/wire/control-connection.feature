# Status: APPROVED 2026-12-07 cc4ea0079b35e564

Feature: Preserve request ordering on the control connection

  # Evidence [CONSTRUCTED]: November 2 release inventory, control routes and local deployment. The socket transport regression sends each byte of a request separately.
  @NET-CTL-001
  Scenario: Control frames may arrive in fragments
    Given an open menu connection
    When one request arrives in fragments
    Then the server handles the request once after the frame is complete

  # Evidence [CONSTRUCTED]: November 2 release inventory, control routes and local deployment. Supported requests bracket an unsupported route on one control socket.
  @NET-CTL-002
  Scenario: An unsupported request leaves the connection usable
    Given a client is connected to the control server
    When it sends an unsupported request between supported requests
    Then that request receives no reply and the supported replies arrive in request order
