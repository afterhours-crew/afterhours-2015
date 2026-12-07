# Status: APPROVED 2026-12-07 999c0b3f3b80f3dc

Feature: Delivering world-object calls

  # Evidence [CONSTRUCTED]: The world-session test fills the send window, supplies a real acknowledgement and decodes the resulting event envelope.
  @WLD-RPC-001
  Scenario: A queued object event survives a full send window
    Given a world object is replicated and the server has queued an event for it
    When the reliable send window fills and a client acknowledgement later frees space
    Then the server sends the queued event once with its original sequence and payload
