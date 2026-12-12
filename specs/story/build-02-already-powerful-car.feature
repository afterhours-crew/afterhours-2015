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

  # Evidence [TRACED]: the installed build02 chapter (research gap-grounding/briefs/g2-build02.txt; the server's reader `nfs_content::progression::delays::rep_lull` refuses any other shape) activates `Rep lull Delay` (Delay #90, 10 s) when `Obj01b Circuit Race` completes and `Rep lull` when that delay completes. `Rep lull` is completed by the `missionprefabs/repmintimelull` instance #1 with margin Int #114 = 25,000. On the objective's activation edge the prefab caches the total REP (IntCache #8; TRACED to the `repscoreprogressionchannel` total) and starts a 180 s and a 1,200 s world-time Delay. CompareInt #4 `A>B` (current REP greater than cached REP + 25,000) and the 180 s Delay meet at EventAndGate #7. The gate or the 1,200 s Delay completes the objective. Evidence [OBSERVED]: official Amy Medium telemetry: the Time Attack objective at 1717 s, `Rep lull Delay` at 1727 s and `Rep lull` at 2664 s.
  @STY-B02-004
  Scenario: After Amy's first Build 02 race, the REP lull completes once the driver has earned more than 25,000 REP and three minutes have passed
    Given the driver has finished in the top two of the first Build 02 race
    And 10 seconds of world time have passed since then, so the REP lull is active and the server has noted the driver's REP at that moment
    When the driver's total REP is more than 25,000 above the noted REP
    And at least 180 seconds of world time have passed since the REP lull became active
    Then the server completes the REP lull
    And exactly 25,000 more REP does not complete it

  # Evidence [TRACED]: the same prefab's 1,200 s Delay #6 completes the objective through CompareBool #3 with no REP condition.
  @STY-B02-005
  Scenario: Without enough REP, the REP lull completes after twenty minutes
    Given the REP lull is active
    And the driver has not earned more than 25,000 REP since it became active
    When 1,200 seconds of world time have passed since it became active
    Then the server completes the REP lull

  # Evidence [OBSERVED]: official Amy Medium telemetry `Obj02 Delay` at 2674 s, 10 s after `Rep lull` (2664 s); flow 21 adds build_02_obj02_pho_invite_01 (flat 396, selector 106 method 2) at row 17269 (2674.249 s) and the client reads it at row 17523. Evidence [TRACED]: `Obj02 Delay` (#134, Delay #97, 10 s) is activated by the REP lull's completion. Its completion activates `Obj02 Time Trial + target speed` (#137), whose IsActive sends UniqueMessageSender #168 (no restrictor).
  @STY-B02-006
  Scenario: Ten seconds after the REP lull, Amy invites the driver to the next time trial
    Given the server has completed the REP lull
    When 10 more seconds of world time have passed
    Then the server activates the Build 02 time trial objective
    And Amy's invitation build_02_obj02_pho_invite_01 arrives in the phone, once, with the activation, and is saved

  # Evidence [OBSERVED]: official Amy Medium, all 84 local REP total-keeper calls across three lobbies (research r37/build02-next/check_lull.py): the REP when the lull became active was 1,725,772 and 25,000 more was already crossed at 2466.742 s, yet the objective completed at 2664 s; from the last lobby's starting REP, 1,750,035, the first crossing is exactly 2664.249 s (flow 21 row 16740, a +12,000 race reward), and invitation 396 followed 10 s later. Evidence [INFERRED]: the installed prefab's IntCache #8 has LoadOnCreate and is loaded on the activation edge, so the lull notes the REP again, and starts its 180 s and 1,200 s again, each time it becomes active in a new session; which client or host hook resets it on a rejoin was not traced.
  @STY-B02-007
  Scenario: A REP lull that is active when the driver joins a new session starts again from the driver's REP then
    Given the REP lull was active in the driver's previous session
    When the driver joins a new session with the REP lull still active
    Then the server notes the driver's REP at that moment and counts the 180 and 1,200 seconds from then
    And REP earned before the new session does not count toward the 25,000

  # Evidence [TRACED]: the installed build02 chapter (research r37/build02-next/README.md and check_next.py): EventAndGate #103 (two events) completes `Obj02 Time Trial + target speed` (#137). Its inputs are ParticipantResultReporter #131's Reported (details #100, no score filter, enabled with the objective) and `gatebyproperty` #18, which passes CompareFloat #84 `A>=B` while ParticipantContextReporter #127 (the narrative event's category) reports the participant in context. A is the length (VectorMathOp #177) of RaceVehiclePhysicsQuery #145's velocity behind PropertyGate #38, opened on entering the context; B is the description prefab's Float, 67.05599975585938 m/s (241.4 km/h, 150 mph). Delay #94 resets the gate 5 s after the participant leaves the context. Evidence [OBSERVED]: official Amy Medium flow 21: narrative TT041 tracking from row 20606, the local car's first chassis sample above the threshold at row 21073 (67.1411 m/s, vector [-15.59375, 5.25, -65.09375]), the finish at 129.076 s against the 193 s target; the chassis codec reads an input of 67.056 back as 67.03125 and keeps 67.0625 (r37/build02-next/speed_wire.log). Evidence [INFERRED]: the server counts the speed in the racing phase only (after the countdown, before the finish); the official crossing was 8.516 s after tracking began.
  @STY-B02-008
  Scenario Outline: Amy's time trial completes when the narrative trial finishes after the car reached the target speed in it
    Given the Build 02 time trial objective is active and Amy's invitation was read
    And the driver races the narrative "Red Makes It Faster" time trial
    When the car's reported speed, as the server decodes it, reaches <speed> m/s during the race
    And the driver finishes the trial
    Then the server <outcome> the time trial objective

    Examples:
      | speed                                   | outcome                  |
      | 67.03125 (an input of 67.056 on the wire) | does not complete        |
      | 67.0625                                 | completes                |
      | 67.1411 (the recorded narrative vector) | completes                |
      | 25, finishing after the target time     | does not complete        |

  # Evidence [TRACED]: the context reporter #127 holds the narrative event's category, which the ordinary `time_trial_041` does not carry (asserted by the server test). Evidence [OBSERVED]: official flow 21 ordinary TT041 (root 2968, record 1156712115) also exceeded the threshold, after the objective had completed.
  @STY-B02-009
  Scenario: The ordinary trial at the same speed leaves Amy's objective active
    Given the Build 02 time trial objective is active and Amy's invitation was read
    When the driver finishes the ordinary "Red Makes It Faster" time trial after reaching 67.1411 m/s in it
    Then the server does not complete the time trial objective

  # Evidence [TRACED]: completing #137 activates `Obj03 Delay` (#144, Delay #96, 10 s world time), whose completion activates `Obj03 Time Trial` (#133, the TT042 objective). Evidence [OBSERVED]: official flow 21 adds build_02_obj03_pho_invite_01 (flat 907) at row 28505, about 10 s after the TT041 objective completed, and the client reads it at row 29599. The invitation goes through a picker prefab (#19) between two messages; the installed reader resolves the normal member build_02_obj03_pho_invite_01 to `Obj03 Time Trial` on the normal manager and refuses the recommended member, which no official recording shows.
  @STY-B02-010
  Scenario: Ten seconds after the time trial, Amy invites the driver to the next time trial
    Given the server has completed the Build 02 time trial objective
    When 10 more seconds of world time have passed
    Then the server activates the Obj03 time trial objective
    And Amy's invitation build_02_obj03_pho_invite_01 arrives in the phone, once, with the activation, and is saved

  # Evidence [TRACED]: the installed `Obj03 Time Trial` (#133) completes through its result reporter and a position == 1 filter, enabled while the objective is active and build_02_obj03_pho_invite_01 or its recommended sibling was read (server reader `nfs_content::progression::results`); a trial reports position 1 when its target is met (proposal trial-position-in-result-filters). Evidence [OBSERVED]: official Amy Medium flow 21, narrative TT042 (root 4197, record 3877085906) finishes at 160.738 s against the 223 s target, after 907 was read at row 29599. Evidence [OBSERVED]: in the client update that enters TT042's start volume 150 (row 39180) the owned car 307 reports zero velocity at [1442.796875, 102.34375, -954.9921875], 0.008 m from the installed restart[0], 34 ms after resting at [-486.7734, 95.5156, 94.7578] (row 39178); the trial's AI route starts from that pose (research r37/build02-next/check_tt042_road: navigation start succeeds there and fails off the road).
  @STY-B02-011
  Scenario Outline: Amy's second time trial completes when the narrative "Tanel's Leap" meets its target
    Given the Obj03 time trial objective is active and Amy's invitation 907 was read
    When the driver finishes the narrative "Tanel's Leap" time trial <result> its target time
    Then the server <outcome> the Obj03 time trial objective

    Examples:
      | result | outcome           |
      | within | completes         |
      | after  | does not complete |

  # Evidence [OBSERVED]: official Amy Medium flow 21 (research r37/build03-lane/check_story_parts.py --part tt042, rows 49632, 49656 and 49975): 399 ms after the narrative TT042 result the host offers IntakeManifoldItemData 918f58f9a6b08c585faf8041195743ed unowned in the shop for 1,520 (sell 988, Items notification, state 4); 6,301 ms after the offer it adds the part message (flat 368, attachment 0024e30277, unread). Evidence [READ]: the installed item document's story unlock for objective 2872098137033055154 (Obj03 Time Trial) names that part. Evidence [TRACED]: the client sends a part message only when the player holds exactly one copy of the part after the grant (the build01 manifold gate of the story rewards specs), so a driver who already holds it gets no message.
  @STY-B02-012
  Scenario: Winning Tanel's Leap offers the intake manifold and sends its part message
    Given the Obj03 time trial objective is active and Amy's invitation 907 was read
    When the driver wins the narrative "Tanel's Leap" time trial within its target time
    Then the server offers the intake manifold in the shop for 1,520, owned by nobody, and saves the offer
    And unless the driver already holds that part, its part message arrives in the phone once, after the offer, and is saved
