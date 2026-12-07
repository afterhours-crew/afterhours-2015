# Status: APPROVED 2026-12-07 007017aade7c230e

Feature: Keep a stopped career recoverable and protect a career in use

  # Evidence [OBSERVED]: portable account-lease and bank-command checks introduced
  # in 4d6fef88 after v0.5.0. The running game holds the same writer lease.
  @SAV-MNT-001
  Scenario: Inspecting a busy account works and changing its cash is refused
    Given the running server holds the local driver's save for writing
    When an operator reads the balance and then tries to change it
    Then the read returns the current balance and the change is refused
    And the saved account is unchanged

  # Evidence [OBSERVED]: E1274 copied-save qualification compared the backup with the
  # original career. The 157d8b1 portable restart check separately reopened the backup.
  @SAV-MNT-002
  Scenario: The backup can be opened separately after a career restart
    Given a stopped account has a car, cash and story progress
    When a full-career restart creates a backup and the backup is opened separately
    Then the backed-up account contains the car, cash and progress it had before the restart
