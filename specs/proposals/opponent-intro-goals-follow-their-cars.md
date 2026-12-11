# Opponents' intro goals follow their cars

Proposed for the owner's approval as an addition to `specs/events/` (no APPROVED or DRAFT scenario
states when an event's AI opponents get their intro goals; no file is changed). Not built: the
lane that found it (round 33, lane acct) had no build target and too little disk for one, and the
calls that share the opponents' row belong to the drift game-mode class another lane is building.
Until a decision is made no test cites a scenario for it.

Status (round 36, lane goals): steps 3 to 5 are built (server 7f209e92, `Step::OpponentIntro` and
`Step::OpponentIntroSwitch`); the tests in `crates/server/src/net/players/events/tests/ai.rs` cite
this file with a `// Proposal:` comment. Step 2 is not built: our opponents' cars are still created
with the game mode, not after it.

Labels: OBSERVED (capture, world time in seconds), READ (file), INFERRED.

## What the official host does

OBSERVED in two captures (mro-easy `runs/chain-3f39bf73-56722cea/ref-mro-.../world.json`, E1026
`ref-e1026-.../world.json`, research `local/mac-port`), 15 events with AI opponents, every one the same (RAN
`cache/scratch/post-prologue/r33/acct/srv/wl.py` over the whole decodes; listings
`off-story-0-3100.txt` and `e1026-goals.txt` beside it):

1. The game mode and the driver's (P's) intro goals are created in one row or the next.
2. The opponents' cars are created AFTER the game mode, over the following 0.3 to 3.1 s, one or two
   per row (each with its bundle's sublevel where one streams).
3. All the opponents' intro goals are created together, in the row after the last opponent car.
4. In a drift trial the opponent's spawn calls on the game mode (`s0 m2`, `s75 m0`, `s75 m1`,
   `s76 m0`, `s76 m1`, `s61 m0`, the AI's participant referenced) stand in that same row.
5. A scripted intro (drift trial, drift contest, touge) switches each car's goal 6.0 to 6.1 s after
   that car's own first goal, so the opponents switch one or more rows after P; all goals are
   deleted together at the intro's end.

| capture, event | mode created | P's goal | opponents' cars | opponents' goals | P switch | opponents switch |
|---|---|---|---|---|---|---|
| mro-easy DriftTrial_023_NAR | 362.151 | 362.151 | 363.342 | 363.443 (+ spawn calls) | 368.241 | 369.541 |
| mro-easy DriftTrial 2718 | 1988.280 | 1988.280 | 1988.764, 1988.866 | 1989.064 | 1994.264 | 1995.063 |
| mro-easy touge 647 | 88.639 | 88.551 | 91.739 to 92.139 | 92.244 | 94.539 | 98.339 |
| mro-easy touge 5113 | 910.154 | 910.058 | 910.451 to 910.951 | 911.151 | 916.051 | 917.152 |
| mro-easy touge 6221 | 1163.355 | 1163.257 | (not listed) | 1165.073 | 1169.255 | 1171.154 |
| mro-easy touge 7096 | 1361.054 | 1360.966 | (not listed) | 1362.753 | 1367.054 | 1368.758 |
| mro-easy touge 8154 | 1517.657 | 1517.657 | (not separated) | 1519.468 | 1523.656 | 1525.557 |
| mro-easy touge 998 | 1638.549 | 1638.549 | 1638.959 to 1640.359 | 1640.464 | 1644.558 | 1646.557 |
| mro-easy drift contest 1971 | 1845.468 | 1845.468 | 1846.863 to 1847.259 | 1847.459 | 1851.559 | 1853.459 |
| E1026 race 649 (racegamemode) | 99.996 | 100.088 | 100.088 to 101.987 | 102.189 | - | - |
| E1026 race 2115 | 396.304 | 396.391 | 397.691 to 398.092 | 398.292 | - | - |
| E1026 race 3349 | 663.296 | 663.396 | 663.396 to 664.496 | 664.695 | - | - |
| E1026 race 4301 | 918.094 | 918.094 | 919.193 to 919.595 | 919.795 | - | - |
| E1026 drift contest 5319 | 1098.694 | 1098.694 | 1100.095, 1100.194 | 1100.299 | 1104.694 | 1106.394 |
| E1026 drift contest 6911 | 1528.303 | 1528.303 | 1529.593, 1529.793 | 1529.993 | 1534.300 | 1535.992 |

How long the host takes to create the cars (0.3 to 3.1 s) is its own streaming time; the ORDER
(mode, cars, then the opponents' goals in one later row, each car's switch on its own clock) is
the same in all 15. One more E1026 drift contest (mode 8069, 1734.894) shows steps 2, 3 and 5 (cars 1736.094 and
1736.194, opponents' goals 1736.395, their switch 1742.398) but no driver goal with the mode, so it is
left out of the table.

## What our server does

READ `crates/server/src/net/players/events/ai.rs` `event_grid` (cars created with the game mode)
and `event_ai_intro` (called from `Step::Started` in `events.rs`: the spawn calls go to the call
queue and the opponents' goals to the same replication output as P's); `Step::IntroSwitch`
switches the opponents in P's switch. RAN, story case `won-drift-trial-023-nar` on server
c63ce117: opponent car 324 with the mode (85.700), P's goals and the opponent's together
(334 and 335, 85.750), the spawn calls behind the start's call burst (86.250), both switches in
one row (91.600), both deletions in one row (96.350).

## Proposed scenario

    Scenario: an event's opponents get their intro goals after their cars
      Given an event with AI opponents starts for the driver
      Then the game mode and the driver's intro goals are created first
      And each opponent's car is created after the game mode
      And the opponents' intro goals are created together, after the last opponent car,
        with the game mode's spawn calls for those opponents
      And in a scripted intro each car switches its scripted input on its own clock,
        from its own first goal

## Effect on the comparison

The keyed MRO row `drifttrial-023-nar` collapses equal neighbouring tokens: the official
`scriptedinputgoal` stream of the event's own two cars is create, delete, create, delete (4);
ours is create, delete (2). With this rule ours would give the same 4. The class still fails on
8 more official tokens that are other participants' goals (participant 99, another player; AI
participants 2051 to 2054 of another event, 465.155 to 476.648), which no server change can
produce in a one-player world.
