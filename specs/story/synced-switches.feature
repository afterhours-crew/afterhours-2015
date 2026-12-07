# Status: DRAFT (not approved)

Feature: Publish story gates from the driver’s saved invitation and objective state

  # Evidence [OBSERVED]: E1288 synced-bool research and the 13 official objective-completion samples. The test drives the account worker, replicated world state and outgoing updates.
  @STY-SYN-001
  Scenario: An invitation read opens the active objective’s switch until the objective is completed
    Given the driver has an active objective and an unread invitation that gates a story switch
    When the account commits the invitation read
    Then the server sends one update opening the switch and repeating the commit does not send another
    When the account commits completion of that objective
    Then the completion update closes the switch

  # Evidence [OBSERVED]: E1288 synced Boolean creation and restoration. The fixture commits the read and attaches a fresh listener to the same account.
  @STY-SYN-002
  Scenario: Loading the saved career includes the current gate values in the initial world state
    Given the driver has saved an open invitation-and-objective gate
    When a new session creates that driver’s story object
    Then its first replicated state already contains the open gate and the next update does not resend it
