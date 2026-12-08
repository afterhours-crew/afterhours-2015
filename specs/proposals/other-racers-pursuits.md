# A cop in another racer's pursuit

Proposed for the owner's approval as additions to the draft
`specs/police/pursuit-cops-joining-and-dropping.feature`. No spec file is changed.

Reason: the client's host keeps one pursuit per racer and a cop belongs to at most one of
them. The server hosts one racer per world, so it never has a second pursuit; the rule only
shows in a replay of a recording whose host had other human racers. The replay is told which
officers another racer's pursuit held (RECORDED INPUT, `pursuit::others`, replay only), and
the server's own rules then run. A live server has no such input and is unchanged.

## Proposed scenarios

    # Evidence [TRACED, OBSERVED]: TRACED - startPursuit 0x1446357d0, after its facing check,
    #   looks up the mode holding the racer (0x14462d720 at 0x144635a1a) and the mode holding the
    #   cop (0x144635b9c); with both present it returns without joining (0x144635bb2-0x144635bb5).
    #   OBSERVED - drag ep4, racer 401 in pursuit 6328: the host starts racer 108's pursuit with
    #   officer 7564 in row 117306 (+831.904 s, PursuitInfo 3905, deleted in row 118735 at
    #   +859.102 s); the recording client reports [7564, 401] in row 117445 (+834.674 s) and the
    #   host adds nothing to racer 401's pursuit. INFERRED - that the lookup matches a mode by its
    #   participant (its inner predicate 0x144626400 was not read).
    @PUR-COP-JOIN-OTH-001
    Scenario: A cop in another racer's pursuit does not join this one
      Given the pursuit's heat is 3
      And cop A is the only chasing cop
      And cop B is in another racer's pursuit
      When the client reports that cop B sights the pursued racer
      Then cop B is not a chasing cop
      And the CopMap is not sent again
      And no CopJoin fine is charged

    # Evidence [TRACED, OBSERVED, INFERRED]: TRACED - with a held cop and a racer that has no
    #   pursuit, startPursuit moves the cop to the new pursuit (0x144635bbb-0x144635c4a, through
    #   0x14462e190 and 0x14462d200). OBSERVED - drag ep4 row 96415 (+424.697 s): the recording
    #   client reports [33, 103] in row 96404; the host starts racer 103's pursuit with officer 33
    #   (Cops selector 0 method 9) and the same row holds, on racer 401's mode 6328, RpcReferences
    #   selector 1 method 1 and selector 14 method 0, GameModeRoot method 3 and TargetVisibility
    #   selector 46 method 1 naming officer 33: the list calls of a dropped cop (PUR-WIRE-DROP-001).
    #   The officer and its car stay on the host until row 99269 (+480.897 s). The official CopJoin
    #   fine of the next join is in row 96975 (+435.797 s). INFERRED - that the move runs the same
    #   removal as the ChaseInterface drop (the functions behind 0x14462e190 were not read further).
    @PUR-COP-OUT-OTH-001
    Scenario: A chasing cop that another racer's new pursuit takes leaves this pursuit
      Given the pursuit's heat is 3
      And cops A and B are the chasing cops
      When another racer's new pursuit takes cop B
      Then cop B is not a chasing cop
      And the CopMap is sent without cop B
      And cop B leaves the escape list for the final list, the mode and the visibility map
      And the cop count is sent as 1
      And cop B's car is not despawned while the other pursuit holds it

## Not proposed

How long a cop that no pursuit holds stays on a host with several humans (the despawn rule
measures it against every human, PUR-DSP rules) is unchanged. The replay's "kept" interval
(drag ep4 officer 7564 between rows 116349 and 117306) is recorded input of that rule's
outcome on the official host, not a new rule.

## Evidence held with the change

- Research note "Other cars in the Outlaw recordings" (2026-12-08) and its lane-others section.
- Fixture `tools/conformance/fixtures/other-pursuits-drag-ep4-escape.json` (research), written
  by `tools/conformance/other_pursuits.py` from the capture's pursuit timeline.
- Server tests `pursuit::tracker::tests::a_cop_another_racers_pursuit_holds_does_not_join`,
  `pursuit::session::tests::a_cop_another_racers_pursuit_takes_leaves_the_mode_like_a_dropped_one`,
  `net::players::pursuits::tests::a_cop_another_racers_pursuit_holds_is_not_joined_and_a_taken_one_leaves_the_mode`.
