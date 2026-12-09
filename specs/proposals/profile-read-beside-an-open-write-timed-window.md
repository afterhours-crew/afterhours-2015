# Profile read beside an open write transaction: what the 2 s bound times

Proposed for the owner's decision. No feature file and no test is changed by this proposal. It
concerns the unit test `crates/launcher/src/profile/tests.rs`
`a_server_committing_concurrently_never_blocks_or_tears_a_profile`, which no scenario covers
(`specs/launcher/profile-story-view-sessions.feature` has LCH-PRF-001..003, none on concurrent
commits). The test asserts `started.elapsed() < Duration::from_secs(2)` around
`read(&data, 1)` while a second connection holds `BEGIN IMMEDIATE` with an uncommitted update.

Labels: READ (code read), RAN (run by lane r23flaky on 9 December 2026), INFERRED.

## The question

The test's comment says the open write transaction "is invisible to the profile and does not
block it". Only one step inside the timed window can wait on the writer's lock: the save read
(`Saves::profile`). The window also times three steps that never touch the save (READ
`read`, tests.rs): `Saves::open` (path and metadata checks), `content(.., Need::Full)` (four
content JSON files read and parsed), and `contract::testing::validate` (schema generation and
check). Should the 2 s bound time only `Saves::profile`, or the whole `read` as now?

## Evidence

RAN: temporary test-only timing of each step inside the window (diff kept in lane notes
`lane-r23flaky/notes/temporary-instrumentation.diff`, not committed), the launcher lib test binary
run whole (`--include-ignored`, 14 threads) while `server/nfs_server` and `bundle/setup_features`
looped beside it, as the gate's test step runs them (`partest.py`, 3 at a time), machine
1-minute load 120-175 from other lanes as well. 9 timed windows (receipt
`lane-r23flaky/shape-pool/timing.log`):

| run | Saves::open | content | Saves::profile | validate | window | line 748 |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | 0.1 ms | 700 ms | 351 ms | 8 ms | 1.06 s | ok |
| 2 | 0.3 ms | 425 ms | 200 ms | 11 ms | 0.80 s | ok |
| 3 | 0.4 ms | 530 ms | 6 ms | 6 ms | 0.55 s | ok |
| 4 | 0.1 ms | 1889 ms | 415 ms | 590 ms | 3.25 s | FAILED |
| 5 | 0.1 ms | 761 ms | 1031 ms | 1134 ms | 2.94 s | FAILED |
| 6 | 0.1 ms | 3858 ms | 528 ms | 6 ms | 4.60 s | FAILED |
| 7 | 0.1 ms | 9904 ms | 3171 ms | 1243 ms | 14.32 s | FAILED |
| 8 | 0.1 ms | 180 ms | 12 ms | 1096 ms | 1.29 s | ok |
| 9 | 0.3 ms | 287 ms | 178 ms | 44 ms | (run stopped) | - |

- In every failing window most of the time was outside `Saves::profile` (`content` in runs 4,
  6 and 7; `content` and `validate` together in run 5).
- With the window narrowed to `Saves::profile`, runs 4, 5 and 6 would have passed, run 7 would
  still have failed (3.17 s). So narrowing alone does not make the test pass under this load.
- No failure was a lock wait: the reader's busy timeout equals the bound (2 s) and the lock
  holder is on the test thread, so a lock wait ends in `Err(Busy)` at the `unwrap` in `read`,
  never at line 748 (READ, as the round 23 diagnosis found).

## Proposed decision

1. Keep the test and its 2 s bound exactly as they are, and remove the co-scheduling that causes
   the overrun: the lane kit now runs the launcher lib test binary by itself after the 3-wide
   pool (`tools/lane-kit/partest.py`, `KIT_TEST_ALONE`). This changes how the test runs, not
   what it asserts. Done in round 23's flaky-test lane.
2. Owner decision (not done): whether the bound should time only `Saves::profile`, as the
   storage counterpart `crates/storage/tests/inspect.rs`
   `a_concurrent_writer_never_tears_or_blocks_the_view` times only `inspect`. The narrowed form
   would keep the held transaction, the 2 s value, `SAVED_AT` and the contract validation, and
   move `Saves::open`, `content` and `validate` outside the measured window. It changes what
   line 748 measures, so it is proposed here and not made.
