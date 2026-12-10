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
    #   OBSERVED - telemetry (client telemetry seconds, `ctrl/spike-easy/http.txt` lines 720 and
    #   784) records only completions: GAME/PROG/OBJS `coml` of `ThreadStartDelay` (obid
    #   0x26670f9570b127e0) at telemetry 1601 and of `TravisIntroDelay` (0x2040b9a445e52b7e) at
    #   telemetry 1721. They support s253 m2 = `ThreadStartDelay`'s completion and s252 m2 =
    #   `TravisIntroDelay`'s completion.
    #   RAN - our server (lane travcases, case won-travis-advice, decoded rows of our session): the
    #   server sends `ThreadStartDelay`'s completion as s253 m2, `TravisIntroDelay`'s activation as
    #   s252 m0, `TravisIntro`'s activation as s251 m0 and `TravisIntroDelay`'s completion as s252
    #   m2, each on the progression object with 5 bits 00000. The server numbers these selectors
    #   from the installed progression layout, the same numbers as the official calls above.
    #   INFERRED - that the official s252 m0 and s251 m0 are `TravisIntroDelay`'s and
    #   `TravisIntro`'s activations: no telemetry records activations, and no trace or vault entry
    #   names these selectors. Under that reading the official s252 m0 (1,582.438 s) comes 103 ms
    #   BEFORE s253 m2 (1,582.541 s), while the installed graph activates #16 only on #18's
    #   completion: that is a contradiction in the official rows, evidence against reading s252 m0
    #   as that activation or against m0/m2 meaning activation/completion. This proposal builds
    #   no claim on the official s252 m0 or s251 m0.
    #   OBSERVED - the other 74 calls of selectors 251-253 in spike-easy (RAN grep of
    #   `tl-spike-easy-all.txt`, every s251/s252/s253 line not on the progression object): 73 host
    #   calls and 1 client call (30.683 s, client s253 m2 on SubLevel 321 with Player 30, 7 bits
    #   0000000). All reference SubLevel ghosts (223, 225, 229, 239, 247, 321); 48 also reference
    #   Participant 362. 49 carry 5 bits, 24 carry 37 bits (for example 368.227 s, host s253 m0 on
    #   SubLevel 223 with Participant 362, ...00011), 1 carries 7 bits. They come at event
    #   transitions, up to 2,225.042 s. They are not calls on the progression object, and this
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
    #   every 1.1 s), s251 m0 00000 (on the progression object; read as `TravisIntro`'s
    #   activation, INFERRED above), s106 m2 (37 bits 1000000000001000110101111000000000100: flat
    #   431 `dragracing_01_pho_advice_3`, attachment length 0, flag 0, then 3 bits 100) and s252 m2
    #   01000 (`TravisIntroDelay`'s completion, supported by telemetry 1721). The client's s49 m1
    #   1000000 follows at 1,702.353 s; no other row lies within 100 ms. The row lies 119.797 s
    #   after s253 m2 (`ThreadStartDelay`'s completion, 1,582.541 s). INFERRED: the trailing 3
    #   bits are alignment padding (a 51-bit call header plus 37 = 88 bits; the 51 comes from the
    #   server's own comment, `crates/world/src/messages.rs:79-80`, not a client trace). The
    #   official tail is systematic, not arbitrary: 100 on every 37-bit category add and on this
    #   advice, 000 on the 77-bit unlockmessage in row 78736 (1,588.040 s); padding alone does not
    #   explain that pattern. The driver was inside the ordinary `time_trial_032`
    #   (telemetry 1701 to 1812). The client read the message at 1,751.889 s (client s106 m3, 31
    #   bits 1000000000001000110101111110000). `TravisIntro` completes in no official capture,
    #   though drag races were run afterwards.
    #   RAN - `dragrace01_session`: the 120 s expiry's job carries the advice for `TravisIntro`
    #   (one job: completion, activation, message), the commit leaves `TravisIntro` active and the
    #   message stored, and nothing more is sent; the job's announcement accepts the guarded advice
    #   (`the_travis_intro_delay_expiry_job_announces_the_guarded_advice`; until server 7aae86dd it
    #   refused the job as Shape and every story session reaching the expiry stopped, RAN lane
    #   travcases run1). RAN - story case `won-travis-advice` (lane travcases): the advice row
    #   120 s after the thread start's completion, compared below.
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
  announcement and expires with the advice 120,000 ms later (official: the advice row 119.797 s
  after `ThreadStartDelay`'s completion call). RAN: the session test
  `rep_level_ten_in_a_result_commit_...` asserts the completion at exactly T + 950 ms (with the
  test's `confirm_result` call removed it is announced at T + 1,000 ms and the test fails) and the
  advice within one world tick of 120,000 ms after the completion.
- The completion's announcement waits for the Items notifications queued before it: the
  connection's Items worker announces a committed story step only once no notification is
  pending (READ `crates/server/src/net/items.rs`, `start`). At level 10 the crossing credit
  queues one notification per new part offer, eight 350 ms apart, so the completion leaves later
  than its 1 s deadline (RAN in won-travis-advice: see the row comparison below). INFERRED: this
  queue is the whole of the difference.
- INFERRED (untraced in the game): a save restored at level 10 or more with `ThreadStartDelay`
  active runs the timer from the session's first tick.

## Not built (build limits, not rules)

- The sender's other branch: Or #14's second input, Not of the participant bool that
  BoolParticipantPropertyAccessor #5 reads, is not identified. While the driver is in an event
  whose game mode carries the `dragrace` category, the server sends nothing; the advice follows
  on the first session evaluation after the event releases the driver. Officially the advice may
  arrive inside a drag race when that bool is false; no capture shows it. RAN: the guard's input
  is probed on ordinary events (an ordinary drag race holds the driver in a mode with the sender's
  category, an ordinary time trial does not), and the session test
  `an_active_travis_intro_is_held_inside_a_drag_race_and_sent_after_its_release` moves an
  ordinary drag race's held entry onto the session's entered participant: nothing is sent while
  held, the advice once on the first evaluation after the release (with the guard's held check
  removed from `guarded::advance` the test fails).

## Row comparison with the official rows (argument by argument)

Ours: RAN, lane travcases run3, case `won-travis-advice` (REP level 9 to 10 by the third of three
`sprint_race_007` wins, then 150 s of free roam; decoded rows of our session, world time of the
decode; server 7aae86dd). Official: spike-easy world time (`tl-spike-easy-all.txt`). Every call
within 100 ms of each compared row is listed, in wire order inside its row.

The level call:

| Official (1,581.581 s) | Ours (790.300 s) | Difference |
| --- | --- | --- |
| s5 m0 on `replevelcalculationlogic`, 37 bits: 32 bits carrying 10, then 11111 | s5 m0 on `replevelcalculationlogic`, 37 bits: 32 bits carrying 10, then 00000 | the trailing 5 bits (official 11111, ours 00000; unexplained) |
| right after the race-end rows at 1,581.509 s (the human's s71 m1 11111, s78 m0, the s58/s63-s67 scoring rows) | in the human's finish rows (790.250 s: s58, s66, s67, s65, s63, s64 m0) and their 790.300 s continuation | none in kind |

`ThreadStartDelay`'s completion:

| Official | Ours | Difference |
| --- | --- | --- |
| s252 m0 00000 on the progression object at 1,582.438 s, its own row | s252 m0 00000 on the progression object at 793.450 s, position 0 of the completion's row | ours one row with the completion; officially 103 ms earlier, before the completion (the contradiction named in the evidence above) |
| s253 m2 00000 on the progression object at 1,582.541 s, 960 ms after the level call, in a row with two SubLevel creations, other racers' s78 m0 and s46 m4 | s253 m2 00000 on the progression object at 793.450 s, 3,150 ms after the level call, alone in its row with s252 m0 | the delay: ours 3,150 ms, official 960 ms (the completion waits behind the crossing credit's eight Items notifications, READ `net/items.rs` `start`; INFERRED the whole cause); the official row's other calls belong to the race's other racers, which ours finished earlier |
| within 100 ms: client s51 m2 at 1,582.450 s (103 bits, a SubLevel call of the race); at 1,582.639 s a SubLevel and a Vehicle creation with s8 m0 and s7 m2 on the race game mode | within 100 ms: no other call or file row (ghost state updates and empty rows only) | the race's other racers; not calls of this thread |

The advice row:

| Official (1,702.338 s) | Ours (913.450 s) | Difference |
| --- | --- | --- |
| s49 m0 00000 on a SubLevel (periodic, about every 1.1 s) | none in the row | ours sends its periodic s49 m0 at other times; not part of this thread |
| s251 m0 00000 on the progression object | s251 m0 00000 on the progression object, position 0 | none |
| s106 m2, 37 bits 1000000000001000110101111000000000100 | s106 m2, 37 bits 1000000000001000110101111000000000000, position 1 | the trailing 3 bits: official 100, ours 000 (INFERRED padding, see the evidence above) |
| s252 m2 01000 on the progression object | s252 m2 00000 on the progression object, position 2 | the argument: official 01000, ours 00000 (unexplained; s253 m2 carried 00000 in both) |
| 119,797 ms after s253 m2 | 120,000 ms after s253 m2 | 203 ms (installed Delay #8 is 120 s) |
| within 100 ms: client s49 m1 1000000 at 1,702.353 s | within 100 ms: no other call or file row (ghost state updates and empty rows only) | the client's answer to s49 m0 |
| the driver inside the ordinary `time_trial_032` | the driver in free roam | none for the rule (the sender is guarded only by the drag-race category) |

The read: official client s106 m3, 31 bits 1000000000001000110101111110000 at 1,751.889 s (49.551 s
after the advice); ours the harness's read with the same bits at 921.450 s (8 s after, constructed).
After the advice, our session adds no other message to the end of its decoded rows, and
`TravisIntro` is not completed.

Selectors: our server sends `ThreadStartDelay`'s completion as s253 m2, `TravisIntroDelay`'s
activation as s252 m0, `TravisIntro`'s activation as s251 m0 and `TravisIntroDelay`'s completion
as s252 m2, all on the progression object: the official selectors of the same rows. The case
`won-travis-advice` asserts these selectors, targets and bits (`world_calls`), the 120 s interval,
the in-row order of the advice row and the read's bits.

At level 10 the level's own rows (`won-travis-advice` and `won-rep-level-10`) now send the
unlockmessage (77 bits) before rearfenders (37 bits), the official order of row 78736
(1,588.040 s); until lane lvrows (10 December) ours sent rearfenders first. The rule and its
evidence are in `level-unlock-message-order.md`.

Sessions restored at level 10 or more (RAN run3): a save that holds `TravisIntroDelay` active
(`won-rep-level-11`, `rep-level-10-drift-trial-025`, `rep-level-10-time-trial-020`, each from the
level-10 save) receives the same advice row about 141 s into the session, because the server
restarts the 120 s delay from its full length at load (READ `net/players/objective_timers.rs`;
untraced in the game). A save that already holds the advice (`won-rep-level-12` and the cases after
it) receives nothing.

## Live-run watch list

1. At REP level 10: the thread-start completion after the level-up (ours 3.15 s, official 0.96 s)
   and the 120 s timer starting with it.
2. 120 s later: Travis's advice in the same frame as the intro objective's activation and the
   intro delay's completion; the phone shows `dragracing_01_pho_advice_3`, unread, and reading it
   sends the read.
3. The client's handling of our differing arguments: the advice's trailing 000 (official 100),
   the intro delay's completion 00000 (official 01000), the level call's trailing 00000 (official
   11111). Watch for a missing phone entry or a client error at the advice.
4. Inside a drag race at that moment: no advice until the race ends (our hold; note whether the
   official game would have sent it).
5. `TravisIntro` stays active after drag races; nothing further from Travis.
6. A session loaded at level 10 with the intro delay running: the advice about 120 s after the
   load (our timer restore rule; note when the game sends it).
7. The level-10 rows' order: the unlockmessage before rearfenders, as officially (see level-unlock-message-order.md).
