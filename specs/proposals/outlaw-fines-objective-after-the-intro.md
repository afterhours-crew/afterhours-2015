# The Outlaw fines objective becomes active five seconds after the intro completes

Proposed for the owner's approval as an addition to `specs/police/outlaw-objectives.feature`
(DRAFT; its scenarios start with "the fines objective is active" and none says how it becomes
active) or to `specs/story/objectives-and-timed-steps.feature` (APPROVED 2026-12-07), both
unchanged. No APPROVED scenario states this rule today: `STY-OBJ-001` and `STY-OBJ-002` state
that a successor becomes active and that a gated timer runs its full delay, not this objective,
its delay or its start. Until a decision is made, no test cites a scenario for it.

Labels: TRACED (address), OBSERVED (capture, world time in seconds, row), READ (file and line,
or asset and node), RAN (script and output), INFERRED, CONSTRUCTED. Rows are 1-based positions
in the decode's row list. Telemetry seconds are cited separately from world time.

## Proposed rule (official behaviour)

```gherkin
  Scenario: The fines objective becomes active five seconds after the intro completes
    Given a player who has not completed the intro
    When the player completes the intro's last objective (the return to the garage)
    Then Outlaw 01's start delay is active at once
    And five seconds later the start delay is completed and the fines objective is active
    And the player receives no phone message for it

  Scenario: The completed start delay and the active fines objective survive a restart
    Given a player whose Outlaw 01 start delay completed
    When the server restarts and the player loads the save
    Then the start delay is still completed and the fines objective is still active
    And the start delay does not run again
```

"Outlaw 01's start delay" is the objective with content name `Obj01 Delay`
(2820477066109024165); "the fines objective" is `1000 fines` (2374737825278157855, its text
shows 750), as in the DRAFT file's Background.

## Evidence

- READ (installed `gameplay/progression/missionchapters/outlaw01`, source delta, sha256
  `98e3e88e...`): `RaceObjectiveEntityData` #56 `Obj01 Delay` (stable id link to #22,
  2820477066109024165); event connection #56 (event -401323747) -> `DelayEntityData` #39 (`Delay`
  5.0, `Realm_Server`, `TimeDeltaType_World`, `AutoStart` false) input 5862146; #39 output
  193453899 -> #56 input 448895852 (Server); property connection #56 field 1514830046 -> #62
  `1000 fines` field -1810789047 (the active field; the same target field the chapter interface
  #51 field -69246615 drives on #56). None of the chapter's twelve `UniqueMessageSender` nodes
  (#76 to #87) is connected to #56 or #62 directly: their inputs are the objectives #55, #59 and
  #60, the Bool nodes #28 to #34 and the prefab instances #4 and #8. #62's field 1010522579 also
  feeds the prefab instances #6 and #11 and the result reporter #53; what those instances hold
  was not read here.
- READ (the installation's compiled restoration table, `progression-content.json`): `Obj01
  Delay` is active when 2572055202559303677 (`Return to the garage`, the intro's last objective)
  is completed; `1000 fines` is active when `Obj01 Delay` is completed. Main-branch role 284 is
  `Obj01 Delay` and role 281 is `1000 fines`; a call on the progression entity names its
  objective by that role (`net/players/prologue/story.rs`, `progression_call_lists`: method 0 on
  activation, method 2 on completion).
- OBSERVED (official career-start capture, whole decode): row 61968, 1,247.825 s, selector 176
  method 0 (role 284) among the post-intro activations; row 61973, 1,247.925 s, the intro's last
  completion (`progression_intro` selector 38 method 2); row 62228, 1,252.925 s, exactly selector
  173 method 0 (role 281) then selector 176 method 2 (role 284) on the progression entity. That
  is 5,000 ms after the row of the intro's completion and 5,100 ms after the row of the delay's
  own activation (host rows are 100 ms apart there).
- OBSERVED (the client's telemetry of the same capture): `GAME/PROG/OBJS obdn=Return_to_the_garage`
  at 1269 telemetry s and `obdn=Obj01_Delay obid=$272458f2b69077a5` (2820477066109024165) at 1274
  telemetry s.
- OBSERVED (the next official sessions of that account): Amy Easy (E1026) row 1811, 37.787 s:
  selector 173 method 0 at load (the fines objective announced active) and no selector 176 call
  in the whole session; row 24600, 476.894 s: selector 173 method 2 (the fines objective completed
  by a pursuit; telemetry `Escape_a_$750_fine_pursuit obid=$20f4c3785e63641f` at 491 telemetry s).
  E912: row 1663, 33.235 s, selector 173 method 0 at load.
- No phone row was compared for the 5 s after the intro in the official capture; "no phone
  message" rests on the graph (no sender connected directly; the prefab instances not read) and
  on `messages.rs` ("activates `1000 fines`, which has no invitation"). INFERRED until a row
  comparison is made.

## What the server does

- READ `crates/server/src/messages/chapters/outlaw01.rs` (`delays`, first entry) and
  `messages.rs` (`STORY_DELAYS`): the session runs the timer since commit 4e02fccb; the
  duration comes from the installation (`crates/content/src/progression/delays.rs`,
  `delay_node`); `installed_chapter_tests.rs` checks the installed value 5.
- RAN (prologue replay, server 56722cea, round 31 trial run): the final intro completion commits
  story batch 3000000000000024 and its row (1,237.300 s) carries selector 176 method 0; batch
  3000000000000027 commits 5,000 ms later and its row (1,242.250 s) carries exactly selector 173
  method 0 then selector 176 method 2; the saved story holds the delay completed and the fines
  objective active before and after a server-only restart.
- The research checkers that read this (prologue restart check, phase checks, the phase 13
  comparison) accept exactly this transition since round 31.

## Differences recorded (ours against the official rows)

- The completion call's 5-bit argument: official `01101` (row 62228, selector 176 method 2),
  ours `00000`. The same open question as in `style-01-after-the-diner-video.md` ("The
  objective-completion call ... carries a 5-bit argument"); what the argument means was not
  determined. At a load, official E1026 carries `00011` on selector 173 method 0 and E912
  `00000`; ours at a load was not compared.
- Spacing of the rows: ours 4,950 ms (1,237.300 to 1,242.250 s; the batches are exactly
  5,000 ms apart and their rows leave 100 ms and 50 ms later), official 5,000 ms.
- The official post-intro activations are spread over two rows (7 calls at 1,247.825 s, 5 calls
  and the intro's completion at 1,247.925 s); ours are one row.
- Order against the nine completion-gated tutorial logics (`TUT-PRM-002`): officially they are
  created in row 62223 (1,252.826 s), one host row BEFORE the delay's row; ours creates them in
  the row AFTER it (1,242.300 s against 1,242.250 s). Measured from the customization Enter
  (official 1,247.625 s, ours 1,237.000 s): tutorials 5.2 s official and 5.3 s ours, the delay's
  row 5.3 s official and 5.25 s ours.
- The official row 62228 holds three more calls and one creation, none of them ours: `sublevel`
  (ghost 240) selector 24 method 0, `gameplay/challenges/logic/hitxtrafficcars` (ghost 7127)
  selector 3 method 0 and `sublevel` (ghost 248) selector 1 method 0, each with the second
  reference 7130, and the creation of `Actor` 7132. OBSERVED: 7130 is a `Participant` created in
  row 62218 (1,252.727 s) and deleted at 1,258.326 s, not the player's participant (454); the
  same three calls occur 2,904, 498 and 2,927 times in the capture (in the order named), with
  other second references. They
  register another participant of the official world (other activity; the challenge logic is the
  daily-challenge gap), not the objective's transition. What that participant is was not traced.
- The 60 s sibling `TravisIntroDelay` completes officially 59,900 ms after its own activation
  row (1,247.925 to 1,307.825 s) while `Obj01 Delay` completes 5,100 ms after its own
  (1,247.825 to 1,252.925 s). Both fit "the delay counted from the frame in which the intro
  completed, rounded up to a host frame"; the frame arithmetic is not traced (INFERRED).

- At a load. OBSERVED: the official host announces every active main objective with method 0
  on the progression entity about 2.6 s after it creates that entity: 12 calls in E1026 (rows
  1811 and 1817, 37.787 and 37.886 s; selector 173 first) and 12 in E912 (rows 1663 and 1670,
  33.235 and 33.338 s). RAN on our decodes of server 56722cea: a session loaded from a save with
  the fines objective active (`won-repeat-007-once`) holds no progression call in its first 60 s;
  the server restores the states without calls (READ `crates/server/src/net/players.rs:906`,
  "progression restored; activation RPCs/events are not emitted", since 11221075 of 10 October).
  No checker compares this: the prologue references start from a new career or after the load.
  What the client does with the calls was not traced. This is why the second scenario above
  says nothing about calls at the load.
- From a save in which the start delay is still active (the seed save of the story cases),
  ours completes it 5 s after the load (`amy-won`: selector 173 method 0 and selector 176 method
  2 at 25.900 s, the entity created at 20.850 s). That rests on the timers restored at load
  (READ `objective_timers.rs`; untraced in the game); no official session starts in that state.

## What a live run can still confirm

- That the client shows the fines objective (the Outlaw thread's first entry) about 5 s after
  the final garage scene and shows nothing for the delay itself.
- That nothing visible depends on the 5-bit argument of the completion call.
- That after a server restart the client lists the fines objective and no second activation
  appears, although our host sends no activation call at the load where the official host
  sends twelve.

## Not built / not compared

- The 5-bit argument of completion calls (above).
- The official phone rows of the 5 s after the intro.
