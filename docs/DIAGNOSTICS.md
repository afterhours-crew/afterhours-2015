# Tester diagnostics

The server and terminal launcher share the `nfs-diagnostics` crate.
Each producer defines a serializable Rust struct next to the operation it
owns. The trait gives it a stable event name, a severity and two destinations.

```rust
use nfs_diagnostics::Diagnostic;
use serde::Serialize;

#[derive(Serialize)]
struct CheckpointPassed { event_id: u32, checkpoint: u16 }

impl Diagnostic for CheckpointPassed {
    const NAME: &'static str = "race.checkpoint_passed";
}

let passed = CheckpointPassed { event_id: 17, checkpoint: 3 };
passed.emit();
let json = serde_json::to_string(&passed.record()).unwrap();
```

The example illustrates an extension. Each emitted server line has the
subscriber's UTC time and level, the target `afterhours::diagnostics` and
`diagnostic=` followed by JSON. A launcher receipt serializes the same
envelope directly. Version 1 has `schema`, `event`, `severity` and `fields`.
Consumers should tolerate extra fields and unfamiliar event names. Keep the
meaning, type and units of an existing field stable. Choose a new event name
for an incompatible payload. Use typed IDs, booleans, bounded reason enums
and explicit units. Keep credentials, account names, raw packets and file
contents out of payloads. The launcher owns rotation and on-disk retention.

| Event | Producer and interpretation |
| --- | --- |
| `startup.preflight_failed` | Before setup, serve or start can open a session. The latest safe per-user receipt holds UTC, release, revision, action, check, reason and exit code. |
| `race.finished` | Emitted after the race step is accepted. Includes the selected event and standard event IDs, participant, previous phase, result position, elapsed milliseconds, optional score and optional reward batch. |
| `race.retired` | Emitted after removal succeeds. Records the previous phase, checkpoint index, prior exit choice, busted state and removal reason. |
| `reward.committed` | The store returned the event reward. Join by batch. A replay refers to the same payment. The saved total can be absent on a legacy batch. |
| `leaderboard.queued` | The connection accepted the result for transport. The standard event ID, score, milliseconds, REP and position describe the row. Client display needs a playtest observation. |
| `pursuit.visibility_report` | Each visibility input processed on a committed update records its world time in milliseconds, driver, pursuit mode, officer and decision. Pair `spotter_set` with `spotter_clear` in arrival order, including pairs between samples. A clear has a null officer. A `lost` report with outcome `not_listed` had no effect. A refused report carries its reason. |
| `pursuit.escape_sample` | On a committed phase change and every two seconds during a pursuit, records the participant, mode, world time, phase and remaining hidden time. Compare the sample clock with `host_frame_ms`, the last pursuit simulation update. An advancing frame clock shows the escape check is running. The four hold flags show the initial delay, blocking roadblock, spotter or close police condition. Each listed officer has a sight report, chase membership, distance in metres when known, and crash state. Compare these with the race finish time to follow one chase into free roam. |
| `story.phone` | A static story offer or read transition. The invitation scheduler records eligible choices. The persistence worker records queued work and its result. On success, the row can be missing, unread or read. A conditional offer that lost its selection can finish with the row missing. Failed work carries warning severity. |

For a wrong race reward, find the finish in the incident's session, follow
its batch to the durable reward and compare the standard event with the
queued row. For a missing invitation, follow its manager table and hash
across stages. Server times show when each transition was observed.
Session history reports active-file counts and points to retained segments
when present. Routine empty control packets use debug level.

The executable scenarios and their evidence are in
[preview-diagnostics.feature](../specs/launcher/preview-diagnostics.feature).
