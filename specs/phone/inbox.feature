# Status: APPROVED 2026-12-07 6488e6b069da092e

Feature: Deliver and restore the driver's phone inboxes

  # Evidence [TRACED]: E1026 and E912 phone manager restore order, documented in the November 2 world inventory.
  @PHO-BOX-001
  Scenario: The normal and Underground inboxes each load their own messages before reporting ready
    Given the driver has saved messages in both the normal and Underground inboxes
    When the driver starts a new session
    Then the game receives the normal inbox messages followed by its ready signal
    And it receives the Underground inbox messages followed by that inbox’s ready signal

  # Evidence [TRACED]: The normal and underground message manager restore and delivery calls in E1026 and E912.
  @PHO-BOX-002
  Scenario: Read status survives reconnect and new messages arrive unread
    Given a driver's saved inbox has read and unread messages
    When the server restores the inbox and announces a new message
    Then restored messages keep their saved read flags and the new message is unread

  # Evidence [CONSTRUCTED]: November 2 persistence inventory for account-owned message rows.
  @PHO-BOX-003
  Scenario: Reading an invitation marks only its latest matching delivery as read
    Given the driver has received the same invitation more than once
    When the driver reads it
    Then only the most recent matching delivery is marked read
    And reading it again or reporting an unknown invitation leaves the saved inbox unchanged
