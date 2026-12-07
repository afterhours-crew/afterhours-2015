# Status: DRAFT (not approved)

Feature: Deliver and restore the driver's phone inboxes

  # Evidence [TRACED]: E1026 and E912 phone manager restore order, documented in the November 2 world inventory.
  @PHO-BOX-001
  Scenario: Both phone managers restore their own messages before becoming ready
    Given the driver has normal and underground messages in the save
    When the server restores the phone on session entry
    Then each manager receives its own messages before its initialization completes

  # Evidence [TRACED]: The normal and underground message manager restore and delivery calls in E1026 and E912.
  @PHO-BOX-002
  Scenario: Read status survives reconnect and new messages arrive unread
    Given a driver's saved inbox has read and unread messages
    When the server restores the inbox and announces a new message
    Then restored messages keep their saved read flags and the new message is unread

  # Evidence [CONSTRUCTED]: November 2 persistence inventory for account-owned message rows.
  @PHO-BOX-003
  Scenario: Reading an invitation changes only its latest unread delivery
    Given a static invitation has more than one saved delivery
    When the driver reads it
    Then only the latest matching row is marked read and an unknown or already read message causes no write
