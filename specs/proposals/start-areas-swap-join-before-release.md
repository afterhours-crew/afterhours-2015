# A start area swap subscribes the new start volume before it releases the old one

Proposed for the owner's approval as an addition to the event start specs (the start-area
scenarios under `specs/events/`); no APPROVED scenario states the order of these two calls today,
and no approved file is changed. Until a decision is made, no test cites a scenario for it. The
order below is built (round 32, lane drift): a server rule from the official rows, with the test
`net::players::events::tests::installed::start_area_swap_order`.

Labels: TRACED (address), OBSERVED (capture, world time in seconds, row), READ (file and line),
RAN (script and output), INFERRED, CONSTRUCTED.

## What the official host sends

When a won narrative event completes its story objective, the narrative variant stops being
offered and the ordinary variant of the same event is offered instead. Both variants have a start
volume on the same event scene, on the component
`VolumeParticipantSetFilterEntityData eventlogic(set)`. OBSERVED in the result row of the won
event, both calls naming the driver (RAN `cache/scratch/post-prologue/r32/drift/win.py`, outputs
`off-023.tsv`, `off-025.tsv`, `off-manu.tsv` beside it; the time-trial row from the round 31 dump
`r31/mrorows/dump-tt020/official.tsv`):

| Capture, event | World time | Subscription (method 0, 37 bits) | Release (method 1) |
| --- | --- | --- | --- |
| mro-easy, DriftTrial_023_NAR (game mode 1737) | 477.848 | `s59 m0 a37` | `s32 m1 a5` |
| mro-easy, DriftTrial_025_NAR (game mode 2718) | 2126.467 | `s141 m0 a37` | `s101 m1 a5` |
| mro-easy, Time_Trial_020_NAR (game mode 6766) | 3041.280 | `s79 m0 a37` | `s47 m1 a5` |
| manu-easy, DriftTrial_024_NAR (game mode 3604) | 860.487 | `s50 m0 a37` | `s4 m1 a5` |

The subscription stands before the release in 4 of 4 rows. The whole official order on the scene
in these rows is: the ordinary variant's notification on (method 0), the subscription, the
narrative variant's notification off (method 1), the release (477.848: `s11 m0`, `s59 m0 a37`,
`s12 m1`, `s32 m1`; 2126.467: `s89 m0`, `s141 m0 a37`, `s90 m1`, `s101 m1`; 860.487: `s84 m0`,
`s50 m0 a37`, `s85 m1`, `s4 m1`).

READ (installed catalog, through the test): drifttrial_023's start volume is selector 59 and
drifttrial_023_nar's is 32 on their scene; time_trial_020's is 79 and time_trial_020_nar's 47.
These are the official rows' selectors, so the subscription is the ordinary variant's and the
release the narrative variant's.

## What this server sent

The pass that compares each participant's start areas with what is offered now walked the catalog
once, in record order, and joined or released each event as it came. OBSERVED ours (story case
`won-drift-trial-023-nar`, server 56722cea, 210.300 s): `s12 m1`, `s11 m0`, `s32 m1`, `s59 m0 a37`
(the release before the subscription). For the time trial the record order happened to give the
official order. The keyed MRO comparison row `drifttrial-023-nar` reports this as the failing
class `scene district06_drifttrials VolumeParticipantSetFilterEntityData eventlogic(set)#81`.

## Built

`event_reconcile_areas` in `crates/server/src/net/players/events.rs`: every event that became
available is joined first, then every event that stopped being available is released. Server
rule, not observed: a released event that shares a notification with an event joined in the same
pass is released first, as before, so the shared notification ends switched on (a start volume is
never shared: the catalog refuses two events on one volume, READ
`crates/server/src/event_logic/catalog.rs`, `Catalog::new`).

Installed inputs this changes (enumerated by rule, not by event): every pass in which one event
of a participant's catalog becomes available while another stops being available. In the
installed story that is each narrative event's completion (its ordinary variant takes its place)
and any level or objective change that swaps offered events in one pass. A pass that only joins,
or only releases, sends what it sent before.

Proposed scenario:

```gherkin
Scenario: The ordinary event's start volume is subscribed before the narrative one is released
  Given a driver has won a narrative event whose story objective completes with the win
  When the server replaces the narrative event's start area with the ordinary event's
  Then the server sends the ordinary start volume's subscription for the driver
  And then the narrative start volume's release for the driver
```

## Not built

The order across the two components. The official rows interleave them: notification on,
subscription, notification off, release (4 of 4 rows above). OBSERVED ours after this change
(story case `won-drift-trial-023-nar` on server fcc95f0d, 210.300 s): `s12 m1`, `s11 m0`, then
`s59 m0 a37`, `s32 m1`: both notifications first, and the one switched off before the one
switched on. READ `crates/server/src/net/players/events/discovery.rs`, `State::plan`: the
notifications of events the map owns (`map_owns_notification`) are sent by the map's
notification pass, which lists the sites to switch off before the sites to switch on; the start
area pass does not send them. Not changed in round 32: `plan` serves every map notification, the
official order was read for these four swaps only, and the keyed comparison compares each
component's own call sequence, so it does not report this. It is written here so it is not lost.
