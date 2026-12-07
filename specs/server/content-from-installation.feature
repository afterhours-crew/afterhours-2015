# Status: APPROVED 2026-12-07 e459966067d49f1a

Feature: Prepare the server from the installed game

  # Evidence [CONSTRUCTED]: November 2 release inventory, control routes and local deployment. The canonical content resolver and the server loaders share the released format.
  @SRV-CNT-001
  Scenario: Prepared installation data can be loaded on later starts
    Given a supported installation that has not been prepared
    When the server prepares its content and starts again with the same installation
    Then it can load the generated content and reuses the prepared files on the second start

  # Evidence [CONSTRUCTED]: November 2 release inventory, control routes and local deployment. The installation resolver checks executable identity.
  @SRV-CNT-002
  Scenario: An unsupported game executable is rejected
    Given an installation contains an executable outside the supported build
    When the server resolves its content under the supported build policy
    Then it reports an unsupported executable

  # Evidence [CONSTRUCTED]: November 2 release inventory, control routes and local deployment. The prepared-event cache compares inputs across instances.
  @SRV-CNT-003
  Scenario: A prepared event is rebuilt when its source data changes
    Given the server has a prepared event
    When the installation fingerprint, the game executable fingerprint or the event’s scoring categories change
    Then the event is rebuilt from the new inputs
