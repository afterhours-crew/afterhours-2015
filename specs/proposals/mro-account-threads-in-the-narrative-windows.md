# The official account's other story threads inside the two narrative MRO windows

Proposed for the owner's approval as additions to the Style 01 proposal
(`style-01-after-the-diner-video.md`) and the Travis proposal (`travis-thread-at-rep-level-ten.md`).
No approved or draft file is changed. Nothing here is built: the first change contradicts an
existing server test (below), so it waits for a decision.

Reason (round 34, lane seed, #409): the keyed MRO rows `drifttrial-023-nar` and `timetrial-020-nar`
now compare play from the official mro-easy account's state (story cases
`won-drift-trial-023-nar-mro-account` and `won-time-trial-020-nar-mro-account`, a disclosed
constructed start written by research `tools/conformance/mro_account_seed.py`). From that state the
official rows show three things our server does not do. Times are mro-easy world seconds; selectors
are read with research `tools/conformance/progression_selectors.py` on content b7d6eb89.

## 1. Style 01: `FMV02 Delay` runs and `StyleFMV02` sends its invitation

    # Evidence [READ, OBSERVED]:
    #   READ - installed `gameplay/progression/missionchapters/style01` (project scratch
    #   `gap-grounding/briefs/slim-style01.txt`): Obj05 Touge (#91) COMPLETED -> FMV02 Delay (#94)
    #   Active; FMV02 Delay Activated -> Delay #58 In, Delay #58 Out -> FMV02 Delay Complete;
    #   FMV02 Delay COMPLETED -> StyleFMV02 (#89) Active; StyleFMV02 IsActive -> Msg #116
    #   `style_01_pho_invitefmv02_01` SendMessage; its msg-read and StyleFMV02 IsActive feed
    #   syncedand #2 (the same shape as StyleFMV01's #124 / #6, which the server runs).
    #   OBSERVED - mro-easy: 257.250 s progression s4 m2 (Obj05 Touge completed) and s11 m0 (FMV02
    #   Delay active) in one row; 377.443 s s11 m2 (FMV02 Delay completed), s7 m0 (StyleFMV02
    #   active) and the message s106 m2 a37 in one row: 120.193 s later. The client reads it at
    #   436.655 s (s106 m3); the StyleFMV02 narrative location trigger (sub 4) is created at
    #   436.744 s with s10 m0 on narrativelocations, fires [5, 7] at 436.843 s and lives to
    #   681.749 s; StyleFMV02 completes at 681.947 s (s7 m2) with s28 m0.
    Scenario: Two minutes after the Style touge Manu invites the driver to the second video
      Given the driver has completed Style 01's Obj05 Touge
      When the FMV02 delay's installed time passes
      Then StyleFMV02 becomes active
      And the driver receives `style_01_pho_invitefmv02_01` with it

    Scenario: Reading the second Style invitation opens its narrative location
      Given StyleFMV02 is active and its invitation has arrived
      When the driver reads the invitation
      Then the StyleFMV02 narrative location trigger is created for the driver

Not built, because the server test
`messages::style01_tests::installed_style01_runs_its_two_thread_timers_and_holds_the_rep_lull`
asserts that style01's runtime delays are exactly FMV01 Delay, Obj01 Delay and Obj02 Delay. Running
FMV02 Delay (adding it to `messages/chapters/style01.rs` `delays`, and the invitation to
`invitations`) changes that expected list, and a test's expected value may not be changed without
the owner. A decision is needed: approve this addition and the test's new expected list
`[FMV01 Delay, Obj01 Delay, Obj02 Delay, FMV02 Delay]`.
Owned play cannot reach it yet either (Rep lull Delay is held), so only the constructed start of
`won-drift-trial-023-nar-mro-account` (FMV02 Delay active at load) would exercise it; there the
server restarts the delay from its full length at load (`net/players/objective_timers.rs`), so the
invitation would come about 120 s after the load, inside the trial's window, not 22.4 s after the
window start as officially (the official delay started 98 s before the window).

## 2. The `ThreadStartDelay` / `TravisIntro` thread with `eddie_01_pho_invitefmv_01_x`

    # Evidence [OBSERVED, READ]:
    #   OBSERVED - mro-easy 464.647 s: progression s243 m2 (`ThreadStartDelay`
    #   2708603151901074521 completed), s240 m0 (`TravisIntro` 2363356411691213432 active) and the
    #   message flat 835 `eddie_01_pho_invitefmv_01_x` in one row, 0.532 s after the level call
    #   that takes the account from REP level 19 to 20 (replevelcalculationlogic s5 m0, 464.115 s).
    #   Then 750.950 s s240 m2 / s242 m0 (`TravisIntroDelay` 2751688949700094047 active), 870.851 s
    #   s242 m2 / s224 m0 (`REPgate` 2877399624132675576 active).
    #   READ - installed restoration: `ThreadStartDelay` 2708603151901074521 is active when objective
    #   2572055202559303677 is completed (the same opener as dragrace01's `ThreadStartDelay`
    #   2767197630557661152); `TravisIntro` 2363356411691213432 when it completes;
    #   `TravisIntroDelay` 2751688949700094047 when `TravisIntro` completes. Which mission chapter
    #   holds these objectives is not read yet (none of the server's chapter lists names them).
    #   OBSERVED - the owned stage saves hold 2708603151901074521 active (won-crew-01-stage,
    #   won-outlaw-02-stage); nothing in the server completes it.
    Scenario: The REP level change after level 10 starts the Eddie thread
      Given this thread's ThreadStartDelay is active
      And the driver's REP level is 10 or more
      When the driver's REP level changes
      Then the ThreadStartDelay completes about half a second after the level call
      And TravisIntro becomes active
      And the driver receives `eddie_01_pho_invitefmv_01_x` with it

Not built: the chapter is not identified and its graph is not read (a level-gated delay reader
exists for dragrace01's objective, `nfs_content::progression::delays::level`; it would need this
chapter's CompareBool / CompareInt nodes read first).

## 3. A level-gated thread start fires on a level change, not at load

    # Evidence [READ, OBSERVED]:
    #   READ - `travis-thread-at-rep-level-ten.md`: dragrace01's CompareBool #6 (on change, not on
    #   start) on ThreadStartDelay IsActive and CompareInt #7 (on change, not on start; A = the REP
    #   level, B = 10); `nfs_content::progression::delays::level` module notes the same.
    #   OBSERVED - mro-easy: the account is at REP level 19 at the session start with the Eddie
    #   thread's ThreadStartDelay active, and the thread starts only at the 19 -> 20 change
    #   (464.647 s), not at the load.
    #   READ - server `progression.rs` `timer_objective_at_level`: the level gate is a state
    #   (`level >= g.level`), so a session loaded at level 10 or more with the delay active
    #   completes it one second after the load.
    Scenario: A session loaded above the gate level waits for the next level change
      Given the thread-start objective is active
      And the driver's REP level at load is 10 or more
      When one minute of world time passes without a REP level change
      Then the thread-start objective stays active

Not built: it changes the timing of an existing rule for every restored session at level 10 or
more; whether any approved scenario or test covers a restore at level 10 with the thread-start
still active has to be checked first (none of the current story cases holds that state: the level
producers cross level 10 inside a session).
