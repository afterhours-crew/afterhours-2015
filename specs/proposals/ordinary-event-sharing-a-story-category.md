# An ordinary event that carries a story rule's categories

Proposed for the owner's approval as one addition to the approved
`specs/events/story-variants.feature`, after `EVT-NAR-001`. No approved or draft file is changed.

Reason: the server picks a story completion rule for a finished event by the event's authored
categories alone. The installed ordinary `driftcontest_027` carries every category of the rule of
its story variant `driftcontest_027_nar` (`Obj01 Drift Contest`). Once Style 01 listed that
variant (round 22), the rule was loaded, and an ordinary finish of the contest while that
objective was not active was refused as an inactive story variant: the event was torn down at its
result. Four story cases that had passed before failed this way. The approved `EVT-NAR-001`
already requires the ordinary version to stay playable and to record its attempt after its story
objective is done; this proposal states the rule for every ordinary event whose categories happen
to contain a story rule's, before or after its objective is active.

## Proposed scenario

    # Evidence [RAN, READ, CONSTRUCTED]:
    #   RAN - round 22 receipt (server 9341d51b, story cases `drift-trial-and-contest`,
    #   `won-drift-trial-and-contest`, `won-drift-contest-027-top2`, `won-drift-contest-027-twice`):
    #   the ordinary `driftcontest_027`, won at the amy-won save where `Obj01 Drift Contest` is not
    #   active, logs `owned drift contest timer ended ... position=1`, then
    #   `owned event rejected; scheduling event teardown ... error=Shape`. The same four cases
    #   passed at the previous receipt, before `driftcontest_027_nar` was listed.
    #   READ, installed (asserted by the server test below) - the ordinary `driftcontest_027` and
    #   `driftcontest_027_nar` both carry every category of reporter #87's rule
    #   (`Obj01 Drift Contest`, 2518890563418756813), and both record under one standard event.
    #   Preparation admits a `_nar` or `_pres` event only from the server's story list
    #   (`sprints_gated_cached`), so the server knows which version finished.
    #   RAN - server tests `net::players::events::tests::installed::ordinary_story_category`:
    #   the ordinary contest driven to its timer's end and won, with the rule re-homed on the
    #   test catalog's objective 30 and that objective not yet reached or already completed,
    #   finishes, pays its credit under the shared standard event and completes no objective;
    #   the story variant finished in the same saves is still refused, and completes objective 30
    #   when it is active.
    #   CONSTRUCTED - the rule for an inactive objective is the project's reading of EVT-NAR-001;
    #   no official recording of an ordinary event with these categories finished before or after
    #   its story objective was opened for this proposal.
    @EVT-NAR-002
    Scenario: An ordinary event that carries a story objective's categories is an ordinary attempt while that objective is not active
      Given the driver has not reached, or has already completed, the story objective whose result rule an ordinary event's categories contain
      When the driver finishes the ordinary event
      Then the finish is accepted and adds an attempt to the event's career record
      And no story objective is completed and none of that objective's result messages is sent
      And the story variant of the event, finished in the same state, is still refused

## Not changed, watch in a live run

INFERRED from the installed data, not traced in the client and not observed: when the story
objective IS active, the authored reporter selects by categories only, so an ordinary finish of
`driftcontest_027` completes `Obj01 Drift Contest` as its story variant would. The server keeps
doing that (no approved scenario and no trace says otherwise). Watch item for the next live run:
with `Obj01 Drift Contest` active, finish the ordinary `driftcontest_027` (not the story start)
and record whether the official game would complete the objective; no official recording of that
case was found for this proposal.

## Code

`progression::results::Played` (`Story`, `Ordinary`), from
`event_logic::Content::played` (`request::story_variant`, the same rule preparation uses).
`played_result_objective` and `played_result_feedback` treat a matching rule that is not enabled
as no rule for an ordinary event; `result_objective` and `result_feedback` keep refusing it (they
are the story variant's). Callers: the owned event completion (`events.rs`) and its result report
(`events/reporting.rs`). The latched result messages read their own conditions and never refused.
