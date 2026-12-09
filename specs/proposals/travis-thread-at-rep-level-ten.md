# Travis's thread at REP level 10: the advice message

Proposed for the owner's approval as a new feature file, `specs/story/dragrace-01-travis-intro.feature`
(not written: a new feature is a DRAFT until approved, and this text is its proposed content). No
approved or draft file is changed.

Reason: the server ran nothing of `missionchapters/dragrace01` (#409, gap 22). A driver who reached
REP level 10 never heard from Travis. The chapter's first steps now run (server
`messages/chapters/dragrace01.rs`, the level-gated timer reader
`nfs_content::progression::delays::level`, the context-guarded sender reader
`nfs_content::messages::context_guarded` and its session part
`net/players/active_invitations/guarded.rs`, lane `travis`). What the server holds is a build
limit, not a rule, and is recorded under "Not built" below; how the server times the rule is
recorded under "Implementation notes".

Times: world seconds of the official spike-easy capture (`tl-spike-easy-all.txt`, project
`local/amy-story-e1278/batch-post-amy/families-evidence/`) unless marked as telemetry (client
telemetry seconds, about 19 s ahead of world time in that capture).

## Proposed scenarios

    # Evidence [READ, OBSERVED, INFERRED, RAN]:
    #   READ - installed `gameplay/progression/missionchapters/dragrace01` (graph in project scratch
    #   `gap-grounding/briefs/g2-dragrace01.txt`): `ThreadStartDelay` #18 is active from the chapter
    #   enable; CompareBool #6 (on change, not on start) on #18 IsActive fires CompareInt #7 (on
    #   change, not on start; A = the chapter interface's `RepLevel`, which the progression binds to
    #   the participant integer accessor `repscoreprogressionaccessors` object 6, B = Int #10 = 10);
    #   its A>=B starts Delay #9 (1 s, world time), whose Out completes #18. #18's completion
    #   activates `TravisIntroDelay` #16.
    #   READ - installed REP thresholds (prepared `reputation-thresholds.json`): level 10 starts at
    #   210,098 REP, level 9 at 177,891.
    #   OBSERVED - spike-easy: the five calls s5 m0 on `gameplay/scoring/replevelcalculationlogic`
    #   (ghost 384, with the Player reference) carry 37 bits whose first 32 bits are the new REP
    #   level: 7, 8, 9, 10 and 11 at 524.928, 856.134, 1,224.537, 1,581.581 and 2,192.854 s. The
    #   1,581.581 s call reads 00000000000000000000000000001010 (10), then 11111.
    #   OBSERVED - spike-easy, every call of selectors 251, 252 and 253 whose target is the
    #   progression object (ghost 408, `gameplay/progression/progression`); each carries 5 bits:
    #     38.322 s     s253 m0 00000
    #     1,582.438 s  s252 m0 00000
    #     1,582.541 s  s253 m2 00000   (0.960 s after the level call carrying 10)
    #     1,702.338 s  s251 m0 00000
    #     1,702.338 s  s252 m2 01000
    #   INFERRED - which selector is which objective: s253 = `ThreadStartDelay` (activated at the
    #   chapter enable near the session start, completed after the level reached 10), s252 =
    #   `TravisIntroDelay` (activated at 1,582.438 s, completed 119.900 s later, a 120 s delay),
    #   s251 = `TravisIntro` (activated at 1,702.338 s, never completed). The telemetry completions
    #   agree: `ThreadStartDelay` (obid 0x26670f9570b127e0) at telemetry 1601, `TravisIntroDelay`
    #   (0x2040b9a445e52b7e) at telemetry 1721. No trace or vault entry names these selectors.
    #   OBSERVED - the other 74 calls of selectors 251-253 in spike-easy (for example s253 m0 at
    #   30.922 s, s252 m0 at 32.022 s, s251/s252/s253 m0 at 321.628 s, s253 m0 and s252 m0 at
    #   368.227 s and 574.040 s, s252/s253 m1 at 564.126 s and 613.226 s, up to 2,225.042 s) all
    #   target SubLevel ghosts (223, 225, 229, 239, 247, 321), not the progression object. They
    #   come at event transitions. They are not calls on the dragrace01 objectives, and this
    #   proposal draws nothing from them; which methods they are is unexplained.
    #   RAN - server tests `progression::delays::level::tests` (installed reader) and
    #   `net::players::events::tests::installed::dragrace01_session` (installed catalog).
    @DRG-TRV-001
    Scenario Outline: Travis's thread starts one second after the REP level reaches 10
      Given the dragrace01 thread-start objective is active
      And the driver's REP score gives REP level <level>
      When one minute of world time passes
      Then the thread-start objective <outcome>

      Examples:
        | level | outcome                                          |
        | 9     | stays active                                     |
        | 10    | completes 1 second after the level reached 10     |

    # Evidence [READ, OBSERVED, RAN]:
    #   READ - dragrace01: `TravisIntroDelay` #16's Activated starts Delay #8 (120 s, world time),
    #   whose Out completes #16; #16's completion activates `TravisIntro` #17. Sender #19
    #   (`dragracing_01_pho_advice_3`, no restrictor) sends on And #4 (In1 = #17 IsActive, In2 =
    #   Or #14 of Not #12 (ParticipantContextReporter #15's in-context output, categories
    #   `dragrace`, Active = #17 IsActive) and Not #13 (BoolParticipantPropertyAccessor #5)).
    #   Nothing completes #17.
    #   OBSERVED - spike-easy, one host row at 1,702.338 s: s49 m0 00000 (a periodic call, about
    #   every 1.1 s), s251 m0 00000 (`TravisIntro`'s activation, mapping INFERRED above), s106 m2
    #   (37 bits 1000000000001000110101111000000000100: flat 431 `dragracing_01_pho_advice_3`,
    #   attachment length 0, flag 0, then 3 bits 100 that byte-align the call: 51 header bits plus
    #   37 = 88 bits) and s252 m2 01000 (`TravisIntroDelay`'s completion, mapping INFERRED). The
    #   client's s49 m1 1000000 follows at 1,702.353 s; no other row lies within 100 ms.
    #   1,702.338 - 1,582.438 = 119.900 s. The driver was inside the ordinary `time_trial_032`
    #   (telemetry 1701 to 1812). The client read the message at 1,751.889 s (client s106 m3, 31
    #   bits 1000000000001000110101111110000). `TravisIntro` completes in no official capture,
    #   though drag races were run afterwards.
    #   RAN - `dragrace01_session`: the 120 s expiry's job carries the advice for `TravisIntro`
    #   (one job: completion, activation, message), the commit leaves `TravisIntro` active and the
    #   message stored, and nothing more is sent.
    @DRG-TRV-002
    Scenario: Travis's advice arrives two minutes after the thread starts
      Given the dragrace01 thread-start objective has just completed
      And the driver is not in a drag race
      When 120 seconds of world time pass
      Then Travis's intro objective becomes active
      And Travis's advice message arrives in the same update
      And Travis's intro objective stays active

## Implementation notes (how the server times the rule; not part of the scenarios)

- The level: the session projects the REP level from the committed REP score through the
  installed thresholds, as `nfs_services::stats::Current` does ("RepLevel is projected from its
  score ... never copied from a stale stored level", READ `crates/services/src/stats.rs`); the
  stored `RepValuesTable.RepLevel` cell is not read (RAN: a score of 210,098 with a stale stored
  level 9 starts the timer; 210,097 with a stored level 10 does not).
- The clock: the 1 s timer runs from the session tick that sees the committed generation in
  which the score first reaches level 10; when that generation is a confirmed event result
  (`confirm_result`), from the result's origin one world tick before the commit's tick
  (`progression/timers.rs`), handed to the account worker one tick early and announced at the
  deadline. READ (`progression/timers.rs`, world tick 50 ms): level 10 in a confirmed result
  commit announced at tick T is armed at T - 50 ms, so the completion is announced at T + 950 ms
  (official: 960 ms after the level call); `TravisIntroDelay` then runs from the completion's
  announcement and expires with the advice 120,000 ms later (official: the advice 119.900 s after
  `TravisIntroDelay`'s activation call, 119.797 s after `ThreadStartDelay`'s completion call).
  RAN: the session test `rep_level_ten_in_a_result_commit_...` asserts both within one world
  tick (completion 1,000 ms after T, advice 120,000 ms after the completion).
- INFERRED (untraced in the game): a save restored at level 10 or more with `ThreadStartDelay`
  active runs the timer from the session's first tick.

## Not built (build limits, not rules)

- The sender's other branch: Or #14's second input, Not of the participant bool that
  BoolParticipantPropertyAccessor #5 reads, is not identified. While the driver is in an event
  whose game mode carries the `dragrace` category, the server sends nothing; the advice follows
  on the first session evaluation after the event releases the driver. Officially the advice may
  arrive inside a drag race when that bool is false; no capture shows it. RAN: the guard's input
  is probed on ordinary events (an ordinary drag race holds the driver in a mode with the sender's
  category, an ordinary time trial does not); the session's hold itself is not covered by a
  session test.
- Split frames: officially `TravisIntroDelay`'s activation call (1,582.438 s) left one host frame
  before `ThreadStartDelay`'s completion call (1,582.541 s); the server's commit announces both in
  one frame. This rests on the INFERRED selector mapping above.

## Row comparison with the official advice row (argument by argument)

Our rows are not yet captured: no stored story point reaches level 10 (the highest stored points,
`won-drift-trial-007-nar` and `won-outlaw-02-fmv02`, end at 149,104 REP, level 8). The comparison
below names what the official row holds and what each of ours must match; it is the live-run
watch list until a level-10 producer case exists.

| Official (1,702.338 s) | Ours (from the session tests) | Difference to watch |
| --- | --- | --- |
| s251 m0 bits 00000, `TravisIntro` activation (mapping INFERRED) | activation call from the expiry's commit | argument bits not compared |
| s106 m2 37 bits, flat 431, attach 0, flag 0, alignment bits 100 | `Action::CompleteAndInvite` message, normal manager | the server writes the 3 alignment bits as 000 |
| s252 m2 bits 01000, `TravisIntroDelay` completion (mapping INFERRED) | completion call from the same commit | the 01000 argument (s253 m2 at 1,582.541 s carried 00000) is unexplained and not compared |
| s49 m0 bits 00000 (periodic) and client s49 m1 1000000 at 1,702.353 s | unrelated to this thread | none |
| no other row within 100 ms | | |

## Live-run watch list

1. At REP level 10: the thread-start completion about 1 s after the level-up, and the 120 s
   timer's activation.
2. 120 s later: Travis's advice in the same frame as the intro objective's activation; the phone
   shows `dragracing_01_pho_advice_3`.
3. Inside a drag race at that moment: no advice until the race ends (our hold; note whether the
   official game would have sent it).
4. `TravisIntro` stays active after drag races.
