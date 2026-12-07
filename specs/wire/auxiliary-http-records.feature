# Status: APPROVED 2026-12-07 6661aa18facba4f5

Feature: Store and retrieve each driver's uploaded records

  # Evidence [CONSTRUCTED]: November 2 release inventory, control routes and local deployment. The local HTTP record service reopens an account database and reads back the submitted bytes.
  @NET-AUX-001
  Scenario: A complete wrap upload can be retrieved after restart
    Given the driver has a local wrap record address
    When the driver completes an upload and retries the same bytes
    Then a fresh record service returns those bytes with the original creation and update times

  # Evidence [CONSTRUCTED]: November 2 release inventory, control routes and local deployment. The records handler checks the authenticated user and owner before storage.
  @NET-AUX-002
  Scenario: A driver may write only their own record
    Given a local records session belongs to one driver
    When an upload identifies a different driver as the user or owner
    Then the service refuses the write
