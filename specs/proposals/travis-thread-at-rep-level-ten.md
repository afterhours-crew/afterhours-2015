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
limit, not a rule, and is recorded under "Not built" below.

Times: world seconds of the official spike-easy capture unless marked as telemetry (client
telemetry seconds since boot, about 19 s ahead of world time in that capture).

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
    #   OBSERVED - spike-easy: the REP level calculation call (s5 m0 on
    #   `gameplay/scoring/replevelcalculationlogic`) at 1,581.581 s, at the end of an event;
    #   `TravisIntroDelay`'s activation call (s252 m0, bits 00000) at 1,582.438 s and
    #   `ThreadStartDelay`'s completion call (s253 m2, bits 00000) at 1,582.541 s, one host frame
    #   later; telemetry completion of `ThreadStartDelay` at 1601.
    #   INFERRED - which selector is which objective (from the order and the telemetry); that the
    #   s5 m0 call is the level reaching 10 (the level rows of the capture are not tabulated).
    #   RAN - server tests `progression::delays::level::tests` (installed reader) and
    #   `net::players::events::tests::installed::dragrace01_session` (installed catalog: level 9
    #   never completes the timer, level 10 completes it 1 s after the session sees it).
    @DRG-TRV-001
    Scenario Outline: Travis's thread starts one second after REP level 10
      Given the dragrace01 thread-start objective is active
      And the driver's REP level is <level>
      When the session runs for one minute
      Then the thread-start objective <outcome>

      Examples:
        | level | outcome                                   |
        | 9     | stays active                              |
        | 10    | completes 1 second after the level is seen |

    # Evidence [READ, OBSERVED, RAN]:
    #   READ - dragrace01: `TravisIntroDelay` #16's Activated starts Delay #8 (120 s, world time),
    #   whose Out completes #16; #16's completion activates `TravisIntro` #17. Sender #19
    #   (`dragracing_01_pho_advice_3`, no restrictor) sends on And #4 (In1 = #17 IsActive, In2 =
    #   Or #14 of Not #12 (ParticipantContextReporter #15's in-context output, categories
    #   `dragrace`, Active = #17 IsActive) and Not #13 (BoolParticipantPropertyAccessor #5)).
    #   Nothing completes #17.
    #   OBSERVED - spike-easy, one host row at 1,702.338 s: s251 m0 (bits 00000, `TravisIntro`'s
    #   activation), s106 m2 (37 bits 1000000000001000110101111000000000100: flat 431
    #   `dragracing_01_pho_advice_3`, attachment length 0, flag 0, tail 100) and s252 m2 (bits
    #   01000, `TravisIntroDelay`'s completion); 1,702.338 - 1,582.438 = 119.900 s. Telemetry
    #   completion of `TravisIntroDelay` at 1721. The driver was inside the ordinary
    #   `time_trial_032` (telemetry 1701 to 1812). The client read the message at 1,751.889 s
    #   (client s106 m3, 31 bits 1000000000001000110101111110000). `TravisIntro` completes in no
    #   official capture, though drag races were run afterwards.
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

## Not built (build limits, not rules)

- The sender's other branch: Or #14's second input, Not of the participant bool that
  BoolParticipantPropertyAccessor #5 reads, is not identified. While the driver is in an event
  whose game mode carries the `dragrace` category, the server sends nothing; the advice follows
  on the first session evaluation after the event releases the driver. Officially the advice may
  arrive inside a drag race when that bool is false; no capture shows it. RAN: the guard's input
  is probed on ordinary events (an ordinary drag race holds the driver in a mode with the sender's
  category, an ordinary time trial does not); the session's hold itself is not yet covered by a
  session test (the event harness's participant is not an entered participant).
- The stored level: the server reads `RepValuesTable.RepLevel` of the committed save, so the
  1 s timer starts on the session tick that sees the new level's commit, not on the level
  calculation call itself. A save restored at level 10 or more with `ThreadStartDelay` active
  runs the timer from the session's first tick (the load behaviour is untraced in the game).
- Split frames: officially `TravisIntroDelay`'s activation (1,582.438 s) left one host frame
  before `ThreadStartDelay`'s completion (1,582.541 s); the server's commit announces both in one
  frame.

## Row comparison with the official advice row (argument by argument)

Our rows are not yet captured: no stored story point reaches level 10 (the highest stored points,
`won-drift-trial-007-nar` and `won-outlaw-02-fmv02`, end at 149,104 REP, level 8). The comparison
below names what the official row holds and what each of ours must match; it is the live-run
watch list until a level-10 producer case exists.

| Official (1,702.338 s) | Ours (from the session tests) | Difference to watch |
| --- | --- | --- |
| s251 m0 bits 00000, `TravisIntro` activation | activation call from the expiry's commit | argument bits not compared |
| s106 m2 37 bits, flat 431, attach 0, flag 0, tail 100 | `Action::CompleteAndInvite` message, normal manager | flag and tail bits not compared |
| s252 m2 bits 01000, `TravisIntroDelay` completion | completion call from the same commit | the 01000 argument (the earlier m2 at 1,582.541 s carried 00000) not compared |
| s49 m0 bits 00000 (periodic, every about 1.1 s) and client s49 m1 1000000 at 1,702.353 s | unrelated to this thread | none |
| no other row within 100 ms | | |

## Live-run watch list

1. At REP level 10: one host frame with the thread-start completion about 1 s after the level-up
   message, and the 120 s timer's activation.
2. 120 s later: Travis's advice in the same frame as the intro objective's activation; the phone
   shows `dragracing_01_pho_advice_3`.
3. Inside a drag race at that moment: no advice until the race ends (our hold; note whether the
   official game would have sent it).
4. `TravisIntro` stays active after drag races.
