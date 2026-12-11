# Status: DRAFT (not approved)

Feature: Start Build 02 with a car that already has the power Amy asks for

  # Evidence [OBSERVED]: the official Amy Medium career capture (flow 9, decoded for issue #409 round 37) records the garage video's BuildFMV02 completion at telemetry 746 s and three objective completions sharing 866 s (Obj01 Delay, Obj01 Msg 1, Obj01a Upgrade car HP). Neither lower-power invitation appears in the flows. The installed build02 chapter (READ, research gap-grounding briefs g2-build02) times Obj01 Delay with a 120 s world-time Delay, and its two power comparisons compare the car's maximum power with 350.
  @STY-B02-001
  Scenario: Two minutes after the Build 01 garage video, a car with at least 350 horsepower completes Amy's power objectives at once
    Given the driver has watched the Build 01 garage video, which starts the Build 02 chapter
    And the driver's car has at least 350 horsepower
    When 120 seconds of world time have passed since the chapter started
    Then the server completes the chapter's first timer
    And it completes the "upgrade the car" message objective and the upgrade objective without sending either lower-power invitation

  # Evidence [OBSERVED]: the same capture, flow 9: the host delivers build_02_obj01b_pho_invite_caralreadypowerful_01 (flat 906, selector 106 method 2) at row 41291, 876.246 s since the first telemetry epoch, ten seconds after the completions of 866 s; the client reads it (method 3) at row 42502. The installed graph sends it through a latch only the power comparisons set, attached to Obj01b Circuit Race, after the 10 s Obj01b Delay.
  @STY-B02-002
  Scenario: Ten seconds later Amy invites the driver to the first Build 02 race with the already-powerful message
    Given the server has completed both power objectives because the car had at least 350 horsepower
    When 10 more seconds of world time have passed
    Then the server activates the first Build 02 race objective
    And Amy's message for a car that is already powerful arrives in the phone, once, with the activation

  # Evidence [CONSTRUCTED]: a decision was made to build only the path the official recording shows. The installed lower-power path (invitations build_02_obj01_pho_invite_01 and build_02_obj01_pho_invite01_01, a 20 s delay after a read and the upgrade completion) has no official recording yet.
  @STY-B02-003
  Scenario: Below 350 horsepower the chapter waits at Amy's power objective
    Given the Build 02 chapter's first timer has completed
    And the driver's car has less than 350 horsepower, or no car can be read
    When any amount of world time passes
    Then the server completes neither power objective and sends no Build 02 race invitation
