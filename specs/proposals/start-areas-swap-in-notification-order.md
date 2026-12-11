# A start area swap sends each event's map notification, then its start volume, the ordinary event first

Proposed for the owner's approval as an addition to the event start specs (the start-area
scenarios under `specs/events/`); no APPROVED scenario states the order of these calls today,
and no approved file is changed. Until a decision is made, no test cites a scenario for it. The
order below is built (round 33, lane drift2): a server rule read from the official rows, with the
tests in `net::players::events::tests::installed::start_area_swap_order`.

This file replaces round 32's `start-areas-swap-join-before-release.md`. That rule ("every newly
offered event is joined before a withdrawn one is released") was read from four rows of one
direction and is refuted by the other direction: 21 of 38 official swap rows release first.

Labels: TRACED (address), OBSERVED (capture, world time in seconds, row), READ (file and line),
RAN (script and output), INFERRED, CONSTRUCTED.

## What the official host sends

A narrative event and the ordinary event of the same name stand on one event scene. While the
story objective of the narrative variant is active the narrative variant is offered and the
ordinary one is not; before and after, the ordinary one is offered. Each variant has two things
on the scene: a map notification (a call that names the scene only; method 0 switches it on,
method 1 off) and a start volume on the component
`VolumeParticipantSetFilterEntityData eventlogic(set)` (a call that names the scene and the
driver; method 0 with 37 argument bits subscribes, method 1 releases).

OBSERVED, every official host row that subscribes one start volume and releases another for the
driver on one scene (RAN `cache/scratch/post-prologue/r33/drift2/reduce.py` over the seven
official decodes, then `swaprows.py`, `swapcheck.py` and `swapbits.py`; outputs
`swaprows-<capture>.txt`, `swapbits.txt` beside them): 38 swaps, in mro-easy 16, manu-easy 6,
spike-circuit 8, E1026 6, E1285 2 (career and E994 run 02 have none). In 38 of 38 the four calls
are, in this order and next to each other:

1. the notification with selector K,
2. the start volume call of the same event,
3. the notification with selector K+1,
4. the start volume call of that event.

In 21 swaps the first event is released and the second subscribed (the story objective becomes
active: `N(K) m1`, `V m1`, `N(K+1) m0`, `V m0 a37`); in 17 the first is subscribed and the second
released (the narrative event was completed: `N(K) m0`, `V m0 a37`, `N(K+1) m1`, `V m1`). 13
pairs are seen in both directions, and in 13 of 13 the same event is first both times. So what
decides the order is the event, not whether it is joined or released.

| Capture, pair | Narrative offered (release first) | Narrative completed (subscription first) |
| --- | --- | --- |
| DriftTrial_023 | manu-easy 1033.090: `s11 m1`, `s59 m1`, `s12 m0`, `s32 m0 a37` | mro-easy 477.848: `s11 m0`, `s59 m0 a37`, `s12 m1`, `s32 m1` |
| Time_Trial_020 | mro-easy 2853.678: `s14 m1`, `s79 m1`, `s15 m0`, `s47 m0 a37` | mro-easy 3041.280: `s14 m0`, `s79 m0 a37`, `s15 m1`, `s47 m1` |
| DriftContest_027 | manu-easy 488.883: `s119 m1`, `s169 m1`, `s120 m0`, `s138 m0 a37` | manu-easy 666.287: `s119 m0`, `s169 m0 a37`, `s120 m1`, `s138 m1` |
| DriftTrial_024 | manu-easy 714.885: `s84 m1`, `s50 m1`, `s85 m0`, `s4 m0 a37` | manu-easy 860.487: `s84 m0`, `s50 m0 a37`, `s85 m1`, `s4 m1` |
| DriftTrial_025 | mro-easy 854.251: `s89 m1`, `s141 m1`, `s90 m0`, `s101 m0 a37` | mro-easy 2126.467: `s89 m0`, `s141 m0 a37`, `s90 m1`, `s101 m1` |

READ, the installed content (the test reads it from the installed roster and scene tree): every
event's roster entry lists two notifications on the event scene, the event's own (its
eligibility notification, also in the event's `area_notifications`) and the map's. For
DriftTrial_023, Time_Trial_020 and DriftContest_027 the ordinary variant's map notification
resolves to selector K and its start volume to the second call's selector, the narrative
variant's map notification to K+1 and its volume to the fourth (11, 59, 12, 32; 14, 79, 15, 47;
119, 169, 120, 138). RAN a throwaway probe over every prepared installed event
(`cache/scratch/post-prologue/r33/drift2/probe-notification-order.log`, read by
`probe_read2.py`): in 77 of 77 prepared narrative pairs each variant has exactly one map
notification, the ordinary variant's K and the narrative variant's K+1; the catalog's record
order has the ordinary variant first in 56 pairs and the narrative variant first in 21. So the
first event of a swap is the ordinary variant, and the order of the two is the order of their
map notifications on the scene, which is the content's order.

The same shape, notification then volume for each event, is what the official host sends
whenever it subscribes or releases start volumes together with their notifications: when a
session enters free roam (for example mro-easy 87.940 to 88.340: `N s147 m0`, `V s95 m0 a37`,
`N s368 m0`, `V s295 m0 a37`, ... scene by scene), and when the driver enters or leaves an
event. RAN `burstorder.py` (output `burstorder-all.txt`): it learns each start volume's
notification selector from the rows (the one-reference call directly before the volume call)
and then checks, for every host row and scene with two or more of the driver's start volume
calls, that they stand in ascending order of their notifications. In rows that carry the
notifications this holds in 1,838 of 1,838 row-and-scene groups (mro-easy 500, manu-easy 340,
spike-circuit 350, E1026 121, E1285 266, career 96, E994 run 02 165; the 38 swaps are among
them). Rows that release volumes without their notifications (269 groups ascending, 97
descending) are the session's teardown bursts and are not covered by the rule.

What orders the two events in the host is not traced. TRACED
(`cache/scratch/post-prologue/r33/drift2/TRACE.md`, client call dispatcher `0x14411c9a0`): the
client dispatches each call on its own interface and keeps no state across interfaces, so the
order within a frame has no effect the dispatcher can see; the receivers of the notification and
of the volume filter were not traced. The rule is OBSERVED, 38 of 38 rows in five captures, with
no counter-example found in seven captures (a decision was made that such a rule may be built:
at least three occurrences in two captures, every occurrence fitting).

## What this server sent

Before round 32 the pass that compares a participant's start areas with what is offered walked
the catalog once in record order; the map's notification pass sent its notifications in a block
before it (those switched off, then those switched on). RAN a probe on the installed catalog
(round 32 review): of 77 prepared narrative pairs the catalog has the ordinary variant first in
56 and the narrative variant first in 21, so the two volume calls matched the official order in
both directions for 56 pairs and in neither for 21, and the four calls never interleaved. Round
32's change (joins before releases) matched the completion direction for 77 and the activation
direction for none, and moved `won-style-01-contest-stage` 389.000 away from the official row
manu-easy 488.883.

## Built

`event_reconcile_areas` and `start_area_order` in `crates/server/src/net/players/events.rs`,
`event_area_notifications` in `crates/server/src/net/players/events/discovery.rs`, the per-event
notifications in `crates/server/src/event_logic/catalog.rs` (`Catalog::notifications`):

- The events whose start area changes in a pass go out in catalog order, except that the events
  of one scene take that scene's places in the order of their map notifications on the scene
  (`map_notification`: the roster entry's notification that is not the event's own; the lower
  selector first). An event without a map notification keeps its place after those that have
  one.
- In a pass that swaps start areas for a participant (it joins at least one event and releases
  at least one, the shape of the 38 rows), each changed event sends the pending changes of its
  roster entry's notifications immediately before its start volume call. The map's notification
  pass leaves exactly those changes to the start-area pass and takes them as published when the
  pass commits. A pass that only joins (the session's first subscriptions, an event unlocked) or
  only releases, or that does not reach the start-area reconcile, leaves the notifications to the
  map's own publication as before. The narrowing is this server's own: the official session-entry
  burst does interleave notification and volume (below), but building that moved the timing of
  the whole session by about 100 ms and failed won-time-trial-020-nar's pursuit-order check
  (episodes 5 and 6, deterministic over two runs; cause not found in round 33, lane drift2
  OPEN.md section 7).

Server rule, not observed: the places of different scenes' events against each other stay in
catalog order. The one official row with two scenes (mro-easy 2138.865: scene 264's four calls,
then scene 256's) is one sample and was not compared with the catalog's order.

Installed inputs this changes (RAN the probe named above; the counts are in the lane report):
every pass in which two events of one scene change together and the catalog's record order of
the two differs from their notifications' order, and every swap pass in which a changed event has
a pending map notification (the notification moves from the map's block to the place before its
volume). A pass that changes one event whose notification is already published sends what it
sent before.

Proposed scenarios:

```gherkin
Scenario: An event's map notification is sent just before its start volume call
  Given a driver in free roam
  When an event becomes offered to the driver and another stops being offered in the same step
  Then the server sends each event's map notification change
  And then that event's start volume call for the driver

Scenario: The ordinary event goes first when it is swapped with its narrative variant
  Given a narrative event and the ordinary event of the same name on one event scene
  When one of them stops being offered to a driver and the other becomes offered in the same step
  Then the server sends the ordinary event's map notification and start volume call
  And then the narrative event's map notification and start volume call
```

## Not built, and open differences

- Argument bits. OBSERVED over the 152 calls of the 38 swaps (`swapbits.txt`): every start volume
  subscription ends its 37 bits with 00011 (38 of 38); this server writes 00000. 3 of 38
  releases carry 11111 instead of 00000 (mro-easy 477.848 `s32 m1`, manu-easy 860.487 `s4 m1`,
  spike-circuit 2202.245 `s99 m1`: each releases a narrative drift trial or drift event the
  driver has just won). 3 of 76 notification calls carry a non-zero value (mro-easy 477.848
  `s11 m0` 10010, manu-easy 488.883 `s119 m1` 01100, mro-easy 860.750 `s9 m1` 11001); this server
  writes 00000. The receivers were not traced, so none of these bits is built. For the game
  mode's root interface the trace shows that nobody on the client reads the 5 bits of an
  argument-less call (`TRACE.md` section 2); whether that holds for these scene interfaces is
  not traced.
- Notifications while the driver is in an event. The official host switches every event's map
  notification off with its start volume's release when the driver enters an event and on again
  with the subscription afterwards (the `with N rels` and `with N subs` groups of
  `burstorder-all.txt`). This server releases the volumes and leaves the map notifications on.
  Not built in this round; the rule above then has nothing to send beside those volume calls.
- The first subscriptions of a session. The official host sends notification and volume event by
  event, scene by scene; this server sends the map's notifications in the map's own block and the
  volumes in catalog order (a pass that only joins is not a swap, above), and the official burst
  also carries start volumes of other kinds. Not built: interleaving them moved a story case's
  pursuit timing (above).
- Other notifications in a swap row. E1026 1677.601 and E1285 4327.544 carry two more
  notifications after the four calls (`s56 m0`, `s59 m0`; `s11 m0`, `s14 m0`), which belong to
  no start volume call of the row; what they are was not read.
