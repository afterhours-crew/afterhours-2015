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
    #   after s253 m2 (`ThreadStartDelay`'s completion, 1,582.541 s). The trailing 3 bits are not
    #   explained. Alignment padding was proposed (a 51-bit call header plus 37 = 88 bits; the 51
    #   comes from the server's own comment, `crates/world/src/messages.rs:79-80`, not a client
    #   trace). The official tail is systematic, not arbitrary, and follows the attachment, so
    #   padding alone does not explain it: of the official host's 37-bit s106/s107 m2 adds (no
    #   attachment) 53 of 54 end 0100 and one ends 0011; all 19 of its 77-bit adds (with an
    #   attachment, as the unlockmessage in row 78736 at 1,588.040 s) end 0000 (RAN,
    #   `mgr-calls-{e1026,manu-easy,mro-easy,spike-easy}.txt`). What the tail carries is not
    #   traced. The driver was inside the ordinary `time_trial_032` (telemetry 1701 to 1812). The client read the message at 1,751.889 s (client s106 m3, 31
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
  advice within one world tick of 120,000 ms after the completion. RAN in the story case
  `won-travis-advice` (round 25, lane thread run1): the completion leaves 1,050 ms after the level
  call, two world ticks after that deadline (INFERRED: the worker's job and the announcement each
  take a pass of the world loop, which the session test drives in one tick).
- The completion does not wait for the crossing's Items notifications (round 25, lane thread).
  OBSERVED, official spike-easy (RAN `lane-thread/scripts/findfile2.py` on an uncut re-decode of
  the capture with frame hex: the level-10 frames' Ghost sections stop at an unknown object, so
  the decoder never reaches their file records; the script finds each Items Start by its file
  name and each Items block by its record header, a method that finds exactly the decoded
  Starts and blocks of the level-7, 8 and 9 windows and nothing else; receipts
  `lane-thread/l7-files.txt`, `l8-files.txt` (856,000 to 857,200 ms: Starts in rows 43174,
  43194 and 43215, blocks in rows 43180, 43198 and 43220), `l9-files.txt` and `l10-files.txt`): the level-10 crossing sends nine
  Items files, one at a time, their Starts at 1,581.509, 1,581.837, 1,582.138, 1,582.438,
  1,582.739, 1,583.038, 1,583.349, 1,583.639 and 1,583.939 s (rows 78424, 78441, 78455, 78470,
  78486, 78500, 78514, 78527, 78542), each block about 100 ms after its Start. `ThreadStartDelay`'s
  completion s253 m2 leaves at 1,582.541 s in row 78476, the row of the fourth file's block, with
  five files still to start. So the official host completes the timer 960 ms after the level call
  whatever Items files are still being sent. The server does the same for that completion: a
  timer Delay completion (`Request::timer_completion`: `Complete` or `CompleteAndInvite` of a
  timed objective) is taken while Items notifications are queued or in flight, and its commit is
  announced at once (`net/items.rs` `Exchanges::start`). Two scope choices are a SERVER RULE,
  not official rows (the official rows show only level 10's `ThreadStartDelay` completion, which
  carries no Items file): (a) only timer Delay completions pass the Items gate, and every other
  story request still waits for the queued Items files, as before; nothing official shows that
  other story requests wait; (b) a timer completion whose commit carries Items notifications of
  its own is held until the Items files went out, as every other story commit is; nothing
  official shows how such a commit behaves. Both, and the outbound barrier the timer path keeps
  (an unpublished entry notification or section still holds it back, as `take_story` does), are
  the server's choice of the narrowest change. RAN: the installed session tests
  `thread_past_items` (the completion is announced 1,000 ms after the credit with six of nine
  files unsent; with either gate put back it is announced after the last file, 2,700 ms or
  later; a non-timer request waits for the files; a timer completion is not taken past an
  unpublished entry or section; a timer commit carrying a constructed Items notification of its
  own is held until the files went out, then announced). Changed inputs: every installed timer (the plain delays of build01,
  carstorage01, crew01, outlaw01, outlaw02, dragrace01, style01, hotrods01, speed01 and
  speedlists01, outlaw01's gated delay and dragrace01's level-gated `ThreadStartDelay`) whose
  expiry falls while Items notifications are queued. RAN in round 25 (lane thread run1, server
  304b7b76, 22 story cases, all pass): won-rep-level-5 to 9, won-crew-01-fmv,
  won-crew-01-highrep, won-speed-01-fmv01, rep-level-8-drag-002 and rep-level-8-touge-017 are
  equal on every digest to the round-24 regression's runs (groups g6, g7, g8); won-rep-level-10
  changes in its decode, world flow and save (its `ThreadStartDelay` completion leaves earlier);
  won-rep-level-11 and 12 and rep-level-10-drift-trial-025 and rep-level-12-circuit-015 change
  only in the save they inherit from it; won-travis-advice, won-travis-level-9-quiet,
  won-crew-01-stage, rep-level-9-time-trial-032, rep-level-10-time-trial-020,
  rep-level-11-sprint-035 and rep-level-12-sprint-030 pass but were not digest-compared (no
  complete earlier output on this head).
- The official Items files of the other crossings of that capture (same method, all frames
  decoded there): L7 (level call 524.928 s, row 25558): one file, Start 525.027 s, block 525.228 s,
  Finish 525.427 s; L8 (level call 856.134 s, row 43180): three files, Starts 856.033, 856.432 and
  856.834 s, the first file's block in the level call's row, Finishes 856.335, 856.632 and
  857.131 s; L9 (level call 1,224.537 s, row 61290): one file, Start 1,224.438 s, its block in the
  level call's row, Finish 1,224.637 s. No story timer completes in those windows (no s25x call;
  RAN `lane-thread/scripts/rowlist.py`).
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

The level call (round 24c: the whole official row and every row within 100 ms of it, against
ours; ours RAN, lane travfix run1, case `won-travis-advice`, server 5c3958c8, decode digest-equal
to lane travcases run4; official OBSERVED, `tl-spike-easy-all.txt` lines 31489-31535; ghost
numbers are each session's own):

| Official, in row order | Ours, in row order | Difference |
| --- | --- | --- |
| 1,581.509 s (72 ms before), host: CREATE WanderGoal and SpeedLimitGoal, DELETEs of the race's restart and leave logics and 6 other objects, s7 m1 00000 and s78 m0 (37 bits) on the race game mode, s58/s66/s67/s65/s63/s64 m0 (69 bits each) on SubLevel 169 with Participant 362, s71 m0 00000, s71 m1 11111 and s66 m0 00000 on the race game mode, s84 m0 00000 and s87 m0 00000 on SubLevel 236, s146 m0 00000 on SubLevel 247 | 790.200 s client s105 m2 (71 bits); 790.250 s host: s8 m0 (69 bits) and s7 m2 (133 bits) on the race game mode, s58/s66/s67/s65/s63/s64 m0 (69 bits each) on SubLevel 2 with Participant 181 | ours has no s7 m1, s78 m0, s71 m0, s71 m1 11111 or racegamemode s66 m0 in this row. Ours does create and delete in its 790.250 s row: it creates 6 objects (ghosts 541-543 of blueprint 502, 544 of blueprint 2, a WanderGoal with allocation_serial 41 and a SpeedLimitGoal with allocation_serial 42, the same goal pair the official row creates) and deletes 7 (531, 510, 511, 526, 527, 528, 529) (RAN by the round 24c review on lane travfix run1); the race-end rows are outside this thread (named, not compared further) |
| 1,581.581 s: CREATE `gameplay/raceeventawardsselectionparticipantlogic` | 790.300 s: no creation; an Items file row starts (handler 4) | ours creates no awards-selection logic here |
| (in the 1,581.509 s row) | 790.300 s: s84 m0 00000, s87 m0 00000 on SubLevel 69, s146 m0 00000 on SubLevel 80, positions 0-2 | ours puts these three calls in the level call's row; officially they close the row 72 ms earlier |
| s149 m0 00000 on SubLevel 247 | s149 m0 00000 on SubLevel 80, position 3 | none |
| s5 m0 on `replevelcalculationlogic` with Player 30, 37 bits 0000000000000000000000000000101011111 | s5 m0 on `replevelcalculationlogic` with Player 180, position 4, 37 bits 0000000000000000000000000000101000000 | the trailing 5 bits: official 11111, ours 00000 (unexplained; the official L7, L8 and L9 calls end 01011, 01100 and 01011, L11 11111) |
| s81 m0 on SubLevel 169 with Player 30, 29 bits 10000000000010000000001100001 | MISSING | ours sends no s81 m0 with a Player reference anywhere in the session: all 9 of its host s81 m0 calls carry one SubLevel reference and 5 zero bits |
| s58 m0 on SubLevel 169 with Participant 362, 69 bits 000000000000001101000000111001110000000000000000001000110010100000000 | s58 m0 on SubLevel 2 with Participant 181, position 6, 69 bits 000000000000001100111010000110110000000000000000001000110010100000000 | only bits 17-29 differ: the first 32 bits read 211,483 in ours and 213,223 officially (INFERRED each session's REP total: ours equals the case's REP after the next call); the last 37 bits are equal |
| s81 m0 on SubLevel 169 with Player 30, 29 bits 10000000000010000000001100110 | MISSING | as above |
| s58 m0 on SubLevel 169 with Participant 362, 69 bits 000000000000001101000100110011110000000000000000000000111110100000000 | s58 m0 on SubLevel 2 with Participant 181, position 7, 69 bits 000000000000001100111110000000110000000000000000000000111110100000000 | only bits 17-29 differ: the first 32 bits read 212,483 in ours (the case's final REP) and 214,223 officially; the last 37 bits are equal |
| s49 m0 00000 on SubLevel 169, last in the row | MISSING from this row; ours sends s49 m0 00000 on SubLevel 2 at 789.900 s and 791.000 s | OBSERVED, the official s49 m0 is periodic (1,577.043, 1,578.139, 1,579.239, 1,580.338, 1,581.581, 1,582.739 s: every 1.1 to 1.25 s) and ours too (every 1.1 s); whether its place in the level call's row matters is unknown |
| (none) | s12 m0 on SubLevel 2, position 5, 37 bits 0000000000000000101010111110000000000 | ours sends s12 m0 inside the level call's row; officially s12 m0 on SubLevel 169 comes 358 and 458 ms later (1,581.939 and 1,582.039 s, 37 bits 0000000000000000110110100111011000000, outside 100 ms) |
| 1,581.616 s (35 ms after), client: s49 m1 1000000 and s92 m0 0000000 on SubLevel 169 with Participant 362; 1,581.646 s a deletion | 790.350 s host: s79 m0 on SubLevel 69 and s141 m0 on SubLevel 80, each 37 zero bits with Participant 181; 790.400 s an Items file row (blocks) | the client's s49 m1 answers the s49 m0 (ours answers ours at 789.950 s); ours sends s79 m0 and s141 m0 here, officially not within 100 ms (not searched further) |

OBSERVED, `tl-spike-easy-all.txt`: the official host sends 74 calls s81 m0 on SubLevel 169 with
Player 30 in the capture. They share the row of the level calls at 856.134 s (L8), 1,581.581 s
(L10, two calls) and 2,192.854 s (L11, three calls), but not those at 524.928 s (L7) or
1,224.537 s (L9), and most of them come at other times (for example three at 1,635.740 s). So
s81 m0 [SubLevel, Player] is not a level-call call only; what it carries is not traced.

`ThreadStartDelay`'s completion (round 25: ours RAN, lane thread run1, case `won-travis-advice`,
server 304b7b76, level call at 790.300 s; official rows 78470 and 78476, RAN
`lane-thread/scripts/rowlist.py` on the uncut re-decode). Round 25b re-ran the case (lane thread
run25b, server 099230b1, the same times) and printed every one of our rows from 791.250 to
791.450 s whole, ghost creations and deletions included (RAN `lane-thread/scripts/rows_full.py`
and `ghostrow.py`; receipts `lane-thread/rows-completion-25b.txt`, `ghost-37171.txt`,
`ghost-37174.txt`):

| Official | Ours | Difference |
| --- | --- | --- |
| s252 m0 00000 on the progression object at 1,582.438 s (857 ms after the level call), in row 78470 with s1 m0 00000, s22 m0 00000 and the fourth Items file's Start | s252 m0 00000 on the progression object at 791.350 s (1,050 ms after the level call), position 0 of the completion's row | ours one row with the completion; officially 103 ms earlier, before the completion (the contradiction named in the evidence above; the Items evidence of round 25 does not settle it). The case `won-travis-advice` asserts ours at 950..1,100 ms after the level call; the official 857 ms lies below that window and is not asserted (a named difference: the server activates `TravisIntroDelay` from the completion, as the installed graph does, so it cannot reach 857 ms) |
| s253 m2 00000 on the progression object at 1,582.541 s, 960 ms after the level call, in row 78476 with the fourth Items file's block, other racers' s78 m0 (two), s46 m3 and s46 m4 | s253 m2 00000 on the progression object at 791.350 s, 1,050 ms after the level call, in its row with s252 m0, between the fourth Items file's Start (791.300 s) and block (791.400 s) | the delay: ours 1,050 ms, official 960 ms. Until round 25 ours was 3,150 ms (the completion waited behind the crossing's Items files; now it does not, as officially). The remaining 90 ms: ours leaves two world ticks after its 950 ms deadline (INFERRED: the worker's job and the announcement each take a pass of the world loop); the official row's other calls belong to the race's other racers; ours sends a row read as another racer's finish (INFERRED, see the next row) 50 ms before the completion, in its own row |
| nine Items files: Starts 1,581.509, 1,581.837, 1,582.138, 1,582.438, 1,582.739, 1,583.038, 1,583.349, 1,583.639, 1,583.939 s; in block order the parts 5259d084, 84fd4d22, 9206d0c9, 1ccd712a, then the update of 4dbd4a82, then 53498416, 67c3a91c, 5d289bdd, 96345efa | nine Items files: Starts 790.300, 790.650, 791.000, 791.300, 791.650, 792.000, 792.350, 792.700, 793.050 s; in block order 5259d084, the update of 4dbd4a82, 5d289bdd, 67c3a91c, 84fd4d22, 1ccd712a, 9206d0c9, 96345efa, 53498416 | the count is equal. Different: the spacing (ours 350 ms, official about 300 ms), the first Start (ours in the level call's row, official 72 ms before it) and the order of the files (official neither the authored grant order nor ours; not traced, not built) |
| within 100 ms: client s51 m2 at 1,582.450 s (103 bits, a SubLevel call of the race); at 1,582.639 s a SubLevel and a Vehicle creation with s8 m0 and s7 m2 on the race game mode | within 100 ms (run25b): at 791.300 s host row 37171, which creates a WanderGoal (547, allocation_serial 43) and a SpeedLimitGoal (548, allocation_serial 44), deletes 532 and sends s7 m2 (133 bits), s8 m0 (69 bits), s7 m1 00000, s78 m0, s71 m0 00000, s71 m1 00000, s66 m0 00000 and three more s78 m0, and updates 484, 530 and 484 again (receipt `ghost-37171.txt`, 'updated [484, 530, 484]'); that this row is another racer's finish is INFERRED (the decode names no target object for any of its ten calls, and the participant behind 547 and 548 is not named), then the fourth Items file's Start row at 791.300 s; the completion's own row at 791.350 s holds only s252 m0 and s253 m2 (no creation or deletion); the fourth file's block row at 791.400 s; the remaining rows (all but 37171 and the three rows just named) are ghost rows with nothing created, deleted or updated, movement rows and client acknowledgements | ours, like the official completion, sits among the crossing's Items file rows (officially the fourth file's block is in the completion's own row, ours 50 ms after it). The other racers' calls differ in kind and place: officially s78 m0 (two), s46 m3 and s46 m4 in the completion's row and creations 98 ms after it; ours a row read as a whole racer finish (INFERRED; with its goal pair and the updates of 484 and 530) 50 ms before it and no s46 call. Race calls, not calls of this thread; named, not compared further |

The advice row (ours from lane travcases run3; in lane thread run1, round 25, the same three calls
leave 2.1 s earlier, at 911.350 s, 120,000 ms after the earlier completion; round 25b run25b: the same three calls at 911.350 s, and no other call, creation or deletion from 911.250 to 911.450 s, receipt `lane-thread/rows-advice-25b.txt`):

| Official (1,702.338 s) | Ours (913.450 s) | Difference |
| --- | --- | --- |
| s49 m0 00000 on a SubLevel (periodic, about every 1.1 s) | none in the row | ours sends its periodic s49 m0 at other times; not part of this thread |
| s251 m0 00000 on the progression object | s251 m0 00000 on the progression object, position 0 | none |
| s106 m2, 37 bits 1000000000001000110101111000000000100 | s106 m2, 37 bits 1000000000001000110101111000000000000, position 1 | the trailing 3 bits: official 100, ours 000 (unexplained; the official tail follows the attachment, not padding alone, see the evidence above) |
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
evidence are in `level-unlock-message-order.md`. The rest of that row and its 100 ms
neighbourhood still differ. Officially the row also deletes an Actor and sends s24 m0 00000 on
SubLevel 169 with Participant 7970 before the two adds (OBSERVED, `tl-spike-easy-all.txt`
1,588.040 s; the round 24c review also reads an s3 m1 at the end of the row from
`r21/trace-b/spike-win.jsonl`, not in that decode), and 100 ms later the host creates three
Participants and two Actors and sends s24 m0 on SubLevel 169 at 1,588.240 s (the next racers).
Ours holds only the two adds in its 796.850 s row and no other row within 150 ms of it (RAN by
the round 24c review on `won-travis-advice`). The 37-bit add's tail also differs: ours 0000,
official 0100. Each of these is a named difference, not built.

Sessions restored at level 10 or more (RAN run3): a save that holds `TravisIntroDelay` active
(`won-rep-level-11`, `rep-level-10-drift-trial-025`, `rep-level-10-time-trial-020`, each from the
level-10 save) receives the same advice row about 141 s into the session, because the server
restarts the 120 s delay from its full length at load (READ `net/players/objective_timers.rs`;
untraced in the game). A save that already holds the advice (`won-rep-level-12` and the cases after
it) receives nothing.

## Live-run watch list

1. At REP level 10: the thread-start completion after the level-up (ours 1.05 s, official 0.96 s;
   before round 25 ours 3.15 s) and the 120 s timer starting with it (the intro delay's
   activation: officially 0.857 s, in its own row before the completion; ours 1.05 s, in the
   completion's row); the level's nine Items files
   in a different order from the official one (see the row comparison).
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
8. The level call's row (round 24c): officially s5 m0 is followed in the same row by two s81 m0
   [SubLevel, Player] 29-bit calls, each followed by an s58 m0, then the periodic s49 m0; ours
   sends no s81 m0 with a Player reference in the whole session and no s49 m0 in that row (not
   built yet). Watch the level-up's presentation (the REP level shown, the level-up banner) and
   the client log at the crossing for anything tied to the missing calls.
