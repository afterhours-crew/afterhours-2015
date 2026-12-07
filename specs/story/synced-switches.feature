# Status: APPROVED 2026-12-07 8e12e776bab82faa

Feature: Tell the game which story conditions the driver has met

  # Evidence [OBSERVED]: E1288 synced-bool research and the 13 official objective-completion samples. The test drives the account worker, replicated world state and outgoing updates.
  @STY-SYN-001
  Scenario: A story condition is true while its invitation has been read and its objective is still active
    Given a story condition requires a read invitation and an active objective, and the driver has the objective but has not read the invitation
    When the driver reads the invitation and the server saves that change
    Then the server tells the game once that the condition is now true, even if it processes the same saved change again
    When the driver completes the objective and the server saves that change
    Then the server tells the game that the condition is now false

  # Evidence [OBSERVED]: E1288 synced Boolean creation and restoration. The fixture commits the read and attaches a fresh listener to the same account.
  @STY-SYN-002
  Scenario: The game starts a new session with the story conditions already met in the save
    Given the driver’s save records the invitation as read and the required objective as active
    When the server starts a new world session for that driver
    Then the initial story state sent to the game already shows that condition as true
    And the next update does not announce it again
