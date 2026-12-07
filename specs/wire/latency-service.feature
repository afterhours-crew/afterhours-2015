# Status: APPROVED 2026-12-07 bc5b176d51c42080

Feature: Measure latency on the advertised service

  # Evidence [CONSTRUCTED]: November 2 release inventory, control routes and local deployment. The supported TLS request and UDP latency probe are exercised on bound loopback sockets.
  @NET-QOS-001
  Scenario: The latency service returns its probe endpoint and answers probes
    Given the latency service is listening on its configured address
    When the client requests the latency probe endpoint over TLS and sends probes to it
    Then the service advertises its UDP port and replies to the client's probes

  # Evidence [CONSTRUCTED]: November 2 release inventory, control routes and local deployment. The datagram service tests malformed and oversized probes followed by a valid probe.
  @NET-QOS-002
  Scenario: An invalid probe leaves subsequent probes usable
    Given the latency service is receiving probes
    When an invalid probe is followed by a valid one
    Then the invalid probe receives no reply and the valid one receives its latency reply
