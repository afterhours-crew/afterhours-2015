# The recorded player's own volume reports in a replay, and a drift gate crossed in an event

Proposed for the owner's review. No spec file is changed. It asks for a recorded input of the
replay harness following `other-players-activity-in-a-replay.md` and `recorded-rival-cars-in-a-replay.md`,
and settles the open question of `time-trial-end-rows-against-the-official-runs.md` section 5
(scene 334 selector 9). The server change it describes is covered by the approved scenario
ACT-DRF-003 ("... or is already in another event ... Then the drift corner does not start").

## Why

The keyed MRO narrative rows `timetrial-020-nar` and `drifttrial-023-nar` (gating chain step K,
kept so by the owner on 2026-12-11) fail `externalsetfilter` in both rows. The missing creations
answer P's own client reporting another event's start volume (`[scene, P] m2` inside, `m3` left,
the 103-bit crossing argument). The constructed client of a case drives only its own event, so
the server never sees those reports.

## The reports (OBSERVED, official mro-easy decode, P participant 377)

Written by research `tools/conformance/recorded_volume_reports.py` into
`tools/conformance/fixtures/recorded-volume-reports-mro-tt020.json` and `-mro-drift023.json`
(client rows; scene content key from the host's creation of the sublevel, serializer from the
decode's `publication.component_index`):

| window | time (s) | scene | content key | serializer / selector | m2 / m3 | host answer |
| --- | --- | --- | --- | --- | --- | --- |
| TT | 2925.520 / 2926.553 | 276 district05_drifttrains2 | 4175278609 | 138 / 134 (drifttrain_018) | in / out | filters 6847, 6848 at 2925.678, deleted 2926.678 |
| TT | 2961.420 / 2964.788 | 334 d5_driftcorners | 3956768310 | 10 / 9 | in / out | none |
| TT | 2982.187 / 2983.287 | 342 district05_circuitraces_patch03 | 597803450 | 7 / 6 (circuitrace_019) | in / out | filters 7127, 7128 at 2982.606, deleted 2983.383 |
| TT | 2989.686 / 2990.652 | 276 district05_drifttrains2 | 4175278609 | 49 / 47 (drifttrain_015) | in / out | filters 7147, 7148 at 2989.782, deleted 2990.781 |
| TT | 3020.121 / 3020.354 | 273 district05_touge | 393745777 | 73 / 71 (touge_010) | in / out | filters 7328, 7329 at 3020.280, deleted 3020.482 |
| TT | 3035.889 / 3036.290 | 328 d5_speedruns | 3396410258 | 12 / 10 | in / out | none |
| TT | 3054.024 / 3058.823 | 306 | 1087344248 | 25 / 22 | in / out | donutgamemode 7440 at 3054.179 (after the trial's mode deletion at 3041.482) |
| drift | 467.222 / 467.955 | 341 district06_sprintraces_patch03 | 3292328712 | 140 / 135 (sprint_race_042) | in / out | filters 2070, 2071 at 467.344, deleted 468.142 |

The event names come from the installed start-volume table (`fixtures/event-start-volumes.json`,
content key and serializer). Every token is 0.

## Scene 334 selector 9 is a drift-corner gate, kept through the trial

OBSERVED (host rows, mro-easy): the host joins P to scene 334 selectors 0, 2, 4, 6, 9, 21 and to
scene 328 selectors 10, 12, 17, 27, 42, 44 (`m0`, 2868.077-2868.378). At the time trial's start
(2899.877-2899.977) it removes P from 334 s0/s2/s4/s6 and 328 s12/s17/s44 only; 334 s9/s21 and
328 s10/s27/s42 stay. READ (server `activities.rs` `check_volumes`, `prologue::volumes`): activity
launch volumes (`speedrunprefab`, `driftcornerprefab`) follow Alive and leave at a mode; the
notification areas (`activitynotificationarea`: drift-corner gates and speed-run notification
areas) are spot memberships with their own program. INFERRED from that split: 334 s9 (serializer
10) is a drift-corner gate and 328 s10 (serializer 12) a speed run's notification area; both are
activity volumes, not event start volumes, so neither has a start-volume program or an
external-set filter. The host answers neither report during the trial.

READ (server `activity_modes.rs`): a notification logic (`activitynotificationplb`) is created for
a participant inside its area only when the participant is not blocked (in an owned event, the
intro, outside free roam), so P's client never gets one during the trial: OBSERVED, no creation
after 2961.420 or 3035.889. The gate's set is fed by that logic's facing test (`activities.rs`
module notes: "Drift-corner arming (`activitynotificationplb` per gate)").

The server's difference, fixed: `Runs::crossing` (a gate's entry joins the gate's set when the car
faces it) and `refresh_gates` ran for a blocked participant too. A driver in a race who crossed a
drift gate facing it joined the set, so (a) the gate's set-controlled logic (`ADD_TO_SET`, created
while gated and not in an activity mode) could appear during the race, which the official row
lacks, and (b) the corner stayed armed for 10 s after the gate and a corner entered right after
the race could start. Now a blocked participant's crossing and refresh carry no facing sample, so
it joins no gate set (server test
`net::players::activity_runs::tests::a_gate_crossed_in_an_owned_event_arms_nothing`, ACT-DRF-003).
NOT BUILT: a participant already in a gate set when it becomes blocked keeps that set until it
leaves the gate (the official deinit of the notification logic "leaves the area set" per the
server's own comment; the moment is not traced).

## Proposed recorded input (CONSTRUCTED parts labelled)

`refplay --story-volume-reports <fixture>` (research `reactive_story::recorded_volumes`, capability
`recorded-volume-reports`, used by `won-time-trial-020-nar` with `mro-tt020` and
`won-drift-trial-023-nar` with `mro-drift023`):

- OBSERVED: each report's scene content key, serializer, method and token, in recorded order.
- CONSTRUCTED: the moment each is sent (its official offset from P's own mode creation, 2899.198 s
  TT / 362.151 s drift, applied to the replay's receipt of its own game mode of the case's event);
  the client time inside the call (the replay's clock); the selector is the live scene's own for
  that serializer. A report whose scene or selector is not live in the replay is not sent and is
  listed in the report (`script.volume_reports.not_sent`).
- The server answers by its own rules: an event start volume the participant holds an area for
  while racing gets its external-set filter and linked filters and their deletion at the leave
  (`neighboring_filters_follow_owned_crossings_without_disturbing_the_race`); an activity volume
  of a blocked participant gets nothing.

## Measured (round 35, lane inputs, server e93c2c83, research 3229b15b9)

RAN both plain cases with the option (runs `r35/inputs/runs/r2`, both pass their checks): every
recorded report was sent on the same selector the official client used (TT 14 of 14, drift 2 of
2). The server answered none of the four event start volumes (TT) nor sprint_race_042's (drift):
it holds no start area for those events in these cases. OBSERVED official, the reason the host
answers: it subscribed P to those start volumes before the trial (`m0` on 273 s71, 276 s47 / s134
/ s276, 342 s6 at 2866.777-2866.879, after the map travel; also earlier at 2831.578-2831.879) and
kept them through the race; our server sends no such subscription in the case (no host call on
those scenes' selectors for P). Which of those events is available on the case's account (REP
level 6-7, against the official account's 23) was not settled; lane seed's `-mro-account` cases
carry the official account's level and are the place to measure it. The drift gate and speed-run
area reports got no answer (as officially); the donut report (TT, after the trial) created
`donutgamemode` with `addparticipanttosetlogic`, as officially (3054.179), outside the keyed
window on our side.

Open: the start-volume subscriptions above (server, event availability on this account), and the
official driving path (the replayed car is not at those volumes when the reports are sent).
