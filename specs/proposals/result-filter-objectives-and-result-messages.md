# Objectives behind a result filter, and messages a reported result sends

Proposed for the owner's approval as four additions to the approved
`specs/story/objectives-and-timed-steps.feature`, after `STY-OBJ-002`. The approved file is
unchanged.

Reason: several installed story events do not complete their objective on every finish. A
position filter stands between the event's result and the objective, and other filters on the
same result send one phone message each. The server could read neither shape, so the threads that
use them (Outlaw 02's drift trial, Crew 01's touge, Speed 01's last sprint, Style 01's drift
trial) stopped before them. The readers are now built (`nfs_content::progression::results`,
`nfs_content::messages::result_latch`, `net::players::active_invitations::result_latch`); no
chapter uses them yet, so no behaviour of a running server changes with this proposal.

## Proposed scenarios

    # Evidence [RAN, OBSERVED as cited]: RAN - the installed reader test resolves outlaw02 filter
    #   #75 (position == 1) as the only source of `EVENT: Obj05 Drift trial` Complete, crew01 filter
    #   #69 (position <= 3) of `Obj05 Touge`, speed01 filter #194 (position <= 3) of `Obj6`, and
    #   speed01 `Obj2` on its direct reporter #173. OBSERVED, as cited in the gap-grounding plan
    #   (section 1 and Lane 0; the captures were not opened again for this proposal) - the drift
    #   trial completes on a win (outlaw-medium-long, telemetry 481 s) and the touge on a win
    #   (mro-easy, telemetry 1,808 s); the touge does not complete on 5th place of 5 (mro-easy,
    #   telemetry 1,338 s). The 3rd place that completes Speed 01 Obj2 (spike-easy) is the direct
    #   reporter.
    @STY-OBJ-003
    Scenario Outline: A story objective behind a position filter completes only on a passing result
      Given a story event's objective completes on <rule>
      And that objective is active and its invitation is read
      When the driver finishes the event in position <position>
      Then the objective <outcome>

      Examples:
        | rule                  | position | outcome      |
        | first place           | 1        | completes    |
        | first place           | 2        | stays active |
        | third place or better | 3        | completes    |
        | third place or better | 5        | stays active |
        | any reported result   | 5        | completes    |

    # Evidence [OBSERVED as cited]: the gap-grounding plan, section 1 correction 5 (capture not
    #   opened again) - mro-easy: the first attempt at Crew 01's time trial starts at telemetry
    #   501 s and ends in a bust; it has no end record and the objective stays active until the win
    #   at 804 s.
    @STY-OBJ-004
    Scenario: An event that ends without a reported result completes nothing
      Given a story event's objective completes on any reported result
      When the driver is busted inside the event
      Then the objective stays active
      And no result message is sent

    # Evidence [RAN, OBSERVED as cited]: RAN - the installed reader test resolves each sender's
    #   SendMessage as one Bool that exactly one event sets and nothing clears:
    #   style01 reporter #88 -> Bool #50 -> `style_01_obj02_pho_feedback_01`; outlaw02 reporter #61
    #   -> Bool #31 -> `outlaw_02_obj02_msg_feedback_won_01`; outlaw02 filter #75 (position == 1) ->
    #   Bool #32 -> `outlaw_02_obj05_msg_feedback_goodresult_highrep_01`; crew01 filter #71
    #   (position >= 4) -> Bool #32 -> `crew_01_obj05_pho_invite_retry_01`. OBSERVED, as cited in
    #   the gap-grounding plan, section 1 (captures not opened again) - manu-easy 860.487 s;
    #   mro-easy 3,041.280 s; outlaw-medium-long 473.395 s (row 24536, the winning result's row);
    #   mro-easy 1,334.855 s (after 5th place of 5).
    @STY-OBJ-005
    Scenario Outline: A message tied to an event's result arrives with that result, once
      Given a story event sends a message on <rule>
      And the event's objective is active and its invitation is read
      When the driver finishes the event in position <position>
      Then the message <outcome>

      Examples:
        | rule                  | position | outcome                 |
        | any reported result   | 4        | arrives with the result |
        | first place           | 1        | arrives with the result |
        | first place           | 2        | does not arrive         |
        | fourth place or worse | 5        | arrives with the result |
        | fourth place or worse | 3        | does not arrive         |

    # Evidence [RAN]: each of the four senders is a unique message sender (it sends once), and the
    #   installed reader test finds no second event on its Bool. Whether an official run repeats
    #   one of these results was not searched.
    @STY-OBJ-006
    Scenario: A message tied to an event's result is not sent a second time
      Given the driver already holds the message a story event sends on fourth place or worse
      When the driver finishes the event in position 5 again
      Then no second copy of the message arrives

## Evidence held with the change

- Installed graphs: research workspace `cache/scratch/post-prologue/gap-grounding/briefs/`
  `slim-outlaw02.txt`, `slim-crew01.txt`, `slim-speed01.txt`, `slim-style01.txt`.
- Official deliveries and completions: `gap-grounding/PLAN.md` section 1, with the scripts and
  outputs under `gap-grounding/review/`.
- Tests: `nfs-content` `progression::results::tests::installed_direct_result_filters_resolve`,
  `messages::result_latch::tests::installed_result_latch_messages_resolve`; `nfs-server`
  `net::players::events::tests::installed::latched_result_messages_leave_with_the_reported_result`.

## Not covered

- What position a drift trial reports when its target score is missed, and placing in a touge by
  drift score, are not traced; the scenarios state the rule on the reported position only.
- A bust inside an event with a `bustedinevent` message (outlaw02 #96, #98) is a different sender
  and is not proposed here.
