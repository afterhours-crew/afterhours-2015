# Which locator of a teleport location a travel takes, and the recorded locator of a replay

Proposed for the owner's approval as additions to
`specs/garage/departure-choice-and-map-travel.feature` (APPROVED, unchanged). No approved
scenario states which of a teleport location's locators a travel takes. Tests cite the IDs
below (`crates/server/src/net/players/destinations/tests.rs`).

Labels: OBSERVED (capture, world time in seconds), READ (file or installed content), RAN,
INFERRED, CONSTRUCTED.

## Evidence (#409 round 37, lane locate)

READ - each `TeleportLocationEntityData` links its locators in authored order, eight for every
event start (`crates/content/src/events/restart.rs` `locators`); the lists of the prepared
availability (`availability.teleports.locations`, chain 3f39bf73 matrix prepared cache
`137c58a4...`). TT020's location (district05_timetrials serializer 1, the authored
`layer1_time_trial_020_schematic#39`) has [1461.835, 204.556, -1968.053] first and
[1464.133, 204.591, -1964.779] second; drift023's (district06_drifttrials serializer 3,
`layer1_drift_trial_023_schematic#12`) has [-4916.655, 330.058, 3205.387] fifth.

OBSERVED - every host teleport of the recorded player's car after a map destination request
(s76 m2, its first 96 argument bits the position), matched exactly against those lists, in the
five official decodes of chain 3f39bf73 (scratch `r37/locate/travels.py`, 52 s):

| capture | location | travels (time: slot) |
|---|---|---|
| E994 run 02 | 3805897505 / 183 | 81.480: 0 (travel), 141.082: 1 (no request: the race restart), 248.588: 2 (travel) |
| E1026 | 3805897505 / 183, 1106458398 / 393, 580020980 / 7 | 81.390: 0; 853.093: 0; 1085.696: 0 |
| mro-easy | 3473283570 / 1 | 867.451: 2, 1137.652: 3, 1484.957: 4 |
| mro-easy | 1008401960 / 71 | 691.348: 3, 2822.678: 4 |
| mro-easy | first uses | 3473283570/336 77.339: 1; 1449604034/3 276.246: 4; 1449604034/86 1959.462: 3; 709087876/3 2152.965: 0; 1280497529/1 2858.079: 1 |

So a location rotates by one locator per teleport through it, map travels and restarts alike,
and in a fresh session its first use takes the first locator (E1026, E994: every first use is
slot 0). Not a random draw: every repeated use in the captures is the previous slot plus one
(E994 0, 1, 2; mro 2, 3, 4 and 3, 4); for one location alone three consecutive slots by chance
is 1 in 64.

The mro first uses start at slots 1 to 4. The mro session had other players (eight connections;
touge participants 640 to 643 at 154 s), the locations were created for the recorded client at
24.7 to 29.5 s, and drift023's stood at slot 4 at 276.246 s. INFERRED: the session's other
players had used those locations before the recorded driver; those uses are not in a
one-driver recording (the host sends the teleport to its own client only: no other
participant's s76 m2 row is in any capture).

This server already rotates each location by one per use from the first locator, shared by
every participant of the session (`destinations.rs` `next_point`). Not built: the race restart
keeps its own cursor per event (`events/restart.rs` `choose`), where E994 shows one rotation for
the travel and the restart; that is a separate change for a decision (the in-race Restart check
rule D12 already states the E994 order 0, 1, 2).

## Scenarios

    # Evidence [OBSERVED]: E994 81.480 / 141.082 / 248.588 slots 0, 1, 2; mro 867.451 /
    #   1137.652 / 1484.957 slots 2, 3, 4; E1026 and E994 every first use slot 0.
    @TEL-ROT-001
    Scenario: A teleport location gives its locators in turn, one per travel, to every driver of the session
      Given a session in which no driver has travelled to a teleport location
      When drivers travel to that location one after another, from the garage or from free roam
      Then the first travel takes the location's first installed locator
      And each later travel takes the next locator, after the last the first again

    # Evidence [CONSTRUCTED rule, OBSERVED values]: the mro session's rotation at the recorded
    #   driver's first use (TT020 2858.079 slot 1; drift023 276.246 slot 4) depended on its other
    #   players' earlier travels, which a one-driver recording does not hold. A live server never
    #   takes this input (`net::Serve::recorded_locators` is `None` in every start of its own).
    @TEL-ROT-002
    Scenario: A replay gives the server the locator the official host took at a location's first use
      Given a replay names a teleport location and the exact position of one of its installed locators
      When the session's first travel to that location is chosen
      Then that travel takes the named locator
      And later travels to the location continue the rotation after it
      And a named position that is not exactly an installed locator of the location refuses the travel

## The replay input

refplay `--story-recorded-drive <fixture>` (capability `recorded-client-drive`, proposal
`recorded-client-drive-in-a-replay.md`) already loads the official travel's destination
(asset, object) and its position (the host teleport's first 96 bits). With the drive, refplay
now hands the server that location and position (`nfs_server_owned::net::RecordedLocator`,
report `recorded_input.teleport_locator`). The replay's 0.001 position check (E1026,
`entry_probe.rs` `check_position`) is unchanged and still compares the server's teleport with
the official position.
