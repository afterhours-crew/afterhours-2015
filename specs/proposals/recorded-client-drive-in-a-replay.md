# The recorded player's own driving in a replay, and the odometer across a map travel

Proposed for the owner's review (#409 round 36, lane drive). No spec file is changed. It asks for a
recorded input of the replay harness, following `recorded-volume-reports-in-a-replay.md` and
`recorded-rival-cars-in-a-replay.md`, and records what the official host does with the odometer
when the player map-travels (approved VEH-DIST-001 counts metres between reported positions). No
server rule changes.

## Why

The keyed MRO narrative rows `timetrial-020-nar` and `drifttrial-023-nar` (gating chain step K)
fail `driverdetailslogic` in both rows (round 35: TT official 8 / ours 9, drift official 6 / ours
0). The official player drove in both windows; the constructed client of a resumed prepared event
does not:

- TT: our car stays at the garage spawn [855.39, 102.06, -544.46] until the race clock, then the
  pursuit poses report it at the start line [1625.46, 207.69, -2145.23]; the server counts the
  1,779 m between the two reports as driving (km 70 -> 72 in one publication, 99.6 s).
- Drift: our client sends no movement in the window at all, so nothing is published.

## The official driving (OBSERVED, mro-easy decode, P participant 377)

Client movement records of P's car, read by research `tools/conformance/recorded_client_drive.py`:

| window | map travel request (client) | host teleport | car | position at the teleport | driven in the window |
| --- | --- | --- | --- | --- | --- |
| drift023 (anchor P mode 362.151) | 273.518 `[gameplay, P, district06_drifttrials] s3 m0`, destination selector 2 = TeleportLocation layer1_drift_trial_023_schematic#12 | 276.246 `s76 m2` | 574 | [-4916.655, 330.058, 3205.387] | 4,186 m (355.0-487.7) |
| TT020 (anchor P mode 2899.198) | 2855.594 `[gameplay, P, district05_timetrials] s3 m0`, destination selector 0 = TeleportLocation layer1_time_trial_020_schematic#39 | 2858.079 `s76 m2` | 3324 | [1464.133, 204.591, -1964.779] | 6,586 m (2899.2-3063.4) |

The car rests at the teleport position until the window (drift: from 280 s, the first record of
the extract, to the mode; TT: the first record in the window is 0.15 m from the teleport position).
The distance publications in the windows are listed in `r33/acct/OPEN.md` (TT: km 307 at 2930.879
after 669.8 m, mile 191 at 2939.579; drift: km at 381.042, 410.043, 439.043, 461.242, miles at
393.543, 439.942).

## The odometer across the map travel (OBSERVED; item 3 of the round)

TT window, host rows of `gameplay/driverdetails/driverdetailslogic`:

| time (s) | row |
| --- | --- |
| 2836.477 | ghost 6507 `s2 m0` (km publication) |
| 2855.779 | 6507 deleted |
| 2858.058 -> 2858.092 | P's car record jumps 7,051.1 m (the teleport at 2858.079) |
| 2866.178 | 6651 created |
| 2868.378 | 6651 `s2 m0` + `s3 m0`: km 306 / mile 190 |
| 2930.879 | km 307, 669.8 m of reports after the window start |

The host did not count the 7,051 m: the kilometre count is 306 before and after. In this capture
the driver-details logic's lifetime ends before the teleport and a new one begins after it, so the
rows are explained by the lifetime rule our server already has (a new logic lifetime starts a new
session; `net/players/driving_distance.rs` also rebases on the server's own relocations, among them
a teleport it queued). Whether the host would rebase on a client position jump WITHOUT a relocation
it made is not in the capture (no such jump), so nothing is traced and no server change is
proposed. The relocation the server must see is therefore the teleport itself, which is what this
input gives the replay.

## The recorded input

`nfs-refplay --story-recorded-drive <fixture>` (capability `recorded-client-drive`; fixtures
`mro-drift023`, `mro-tt020`):

1. The fixture's garage destination plan (`fixtures/story-garage-destination-<fixture>.json`,
   format `story-garage-destination-v2`): the official destination (scene, TeleportLocation asset
   and object; OBSERVED from the client's TeleportManager request and the comparison's selector
   map) and the host's teleport position (OBSERVED, the first 96 argument bits of `s76 m2`). The
   resumed story selects it at its garage exit, through the same TeleportManager call the E1026
   garage destination uses (CONSTRUCTED route: the official player selected it on the map from free
   roam). The server teleports the car there by its own rules; refplay checks the teleport position
   against the plan (0.001 bound, as for E1026).
2. The drive (`fixtures/recorded-client-drive-<fixture>.json`): the official records of P's car
   from P's mode creation to the window end (drift: 1,176 of 3,766 records, TT: 331 of 1,074 up to
   2935 s), one per 100 ms and the last (CONSTRUCTED selection; the server samples a reported
   position once a second). OBSERVED values per record: position, orientation, velocity, angular
   velocity, physical state, crashed flag. CONSTRUCTED: the record encoding (the decode keeps no raw
   record bits), the moment of sending (the official offset from P's mode creation applied to the
   replay's own mode receipt), the client clock and the revision.
3. Withheld, with the reason in `script.recorded_drive`, unless the first sample lies within 1 m of
   the car's reported spawn. TT020 ends at the race clock (the pursuit poses drive on, as before);
   drift023 sends every sample.

## What this should change, and what it cannot

- `driverdetailslogic`: the distance counted becomes the official path's (drift 4,186 m from the
  official start; TT the approach from the TeleportLocation to the start line, then the pursuit
  poses), from the seeded account odometer (`mro_account_seed.py`: 306,328 m for TT).
- `drifttrialscorelogic` (`s4 m1` / `s4 m2`, 38 rows): the official host sends them with no client
  call before them, so they follow from the car's motion. Whether our server sends them from the
  replayed motion is measured, not assumed (lane report of round 36).
- Not given: the official client's own score banks (`[drifttrialscorelogic, 0] s4 m0 a39`, five in
  the window, each answered by `Fire [1]`, class `#e3`). They are client calls and would be a
  separate recorded input.

## Status and the open difference

Built in research (refplay `reactive_story::recorded_drive`, entry probe v2 in a resumed story,
`recorded_client_drive.py`, the four fixtures, capability `recorded-client-drive`). No case takes the
option yet. Run with it on the four narrative cases (round 36, `r36/drive/runs/g2`): the resumed
garage exit selected the TeleportLocation and our server teleported the car, but to another locator
of the same destination than the official host chose:

| fixture | official host (OBSERVED) | our server | gap |
| --- | --- | --- | --- |
| TT020 | [1464.133, 204.591, -1964.779] | [1461.835, 204.556, -1968.053] | 4.0 m |
| drift023 | [-4916.655, 330.058, 3205.387] | [-4909.705, 330.058, 3209.349] | 8.0 m |

Our server takes a destination's locators round-robin from the first
(`net/players/destinations.rs` `next_point`, one cursor per destination for the server's lifetime).
The official host's choice is not explained: it may follow the session's earlier travels (the
official session map-travelled before both windows) or a random draw. It needs the official
locator list of each destination and every earlier travel to the same destination in the capture,
then, if it is a rule, a server proposal of its own. Until then refplay's position check (0.001,
as for E1026) refuses the destination and the drive is not given to any case.

Round 37 (lane locate): explained in `teleport-location-rotation.md`. A location rotates by one
locator per teleport, from the first in a fresh session (OBSERVED E994, E1026, mro); the mro
session's rotation at the recorded driver's first use stood where its other players' earlier
travels left it (TT020 slot 1, drift023 slot 4). With the drive, refplay now hands the server
that locator as RECORDED INPUT (`TEL-ROT-002`); the 0.001 check is unchanged.
