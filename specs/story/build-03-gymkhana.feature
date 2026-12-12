# Status: DRAFT (not approved)

Feature: Build 03 opens with the story gymkhana

  # Evidence [OBSERVED]: the official Amy Medium career capture (telemetry seconds and flow 21 phone rows; research scratch r37/build02-next check_build03_opening.py) shows BuildFMV03 completed at 3655 s, Obj01_Delay at 3775 s and Amy's invitation (flat 444, build_03_obj01_pho_invite_01) added at row 73949 in that second. [READ] The installed build03 chapter gives Obj01_Delay a 120 s timer whose completion activates Obj01_Gymkhana, whose activation sends that invitation.
  @STY-B03-001
  Scenario: Two minutes after the Build 02 garage video Amy invites the driver to the gymkhana
    Given the driver has watched the Build 02 garage video
    When 120 seconds have passed
    Then the driver receives Amy's gymkhana invitation

  # Evidence [OBSERVED]: the same capture: the ordinary Gymkhana 022 finished first at 3884 s left the objective active; the story Gymkhana 022 finished first at 4058 s and Obj01_Gymkhana completed at 4057 s. [READ] The objective's result rule accepts only the story event's category (4048558491), only while the objective is active and the invitation has been read, and only with position 1.
  @STY-B03-002
  Scenario: Only first place in the story gymkhana completes Amy's gymkhana objective
    Given the driver has read Amy's gymkhana invitation
    When the driver finishes the story gymkhana in first place
    Then Amy's gymkhana objective is completed
    And a first place in the ordinary gymkhana or a lower place in the story one leaves it open

  # Evidence [OBSERVED]: the same capture: Obj03_Delay completed at 4067 s and the next invitation (flat 309, build_03_obj03_pho_invite01_01) was added at row 88902 in that second. [READ] Obj03_Delay is a 10 s timer activated by the gymkhana objective's completion; it activates the combined Sprint 037 and Touge 010 objective, whose activation sends that invitation. That objective's own completion is not built yet.
  @STY-B03-003
  Scenario: Ten seconds after the gymkhana objective Amy sends her next invitation
    Given the driver has completed Amy's gymkhana objective
    When 10 seconds have passed
    Then the driver receives Amy's invitation to the next two races
