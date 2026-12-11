# A driver holds the start area of every event whose start-volume program holds, seen or not

Proposed for the owner's review (#409, round 36, lane story). No spec file is changed. Built in
server `net::players::events` (`event_area_open`), test
`net::players::events::tests::availability::a_hidden_event_holds_its_start_area_but_offers_no_start_in_free_roam`.

## Rule

- The host subscribes a free-roaming driver to an ordinary event's start volume when the event's
  installed start-volume program holds (player, not in a blocking state, the event's own story
  mission not active-and-incomplete, prestige off), whether or not the event is visible on the
  driver's map (its visibility notifications, which add a REP-level range or a mission completion).
- A race-time report of such a volume is answered like any held start area (the external-set filter
  and its linked filters, deleted at the leave).
- Starting a race still needs the event's visibility (EVT-MAP-001 and the existing start check are
  unchanged). A free-roam entry into a start area the driver cannot see creates nothing (not
  observed either way; it keeps the earlier behaviour, where no such area was held).

## Evidence

- READ (installed availability, dumped with the server's own `event_availability` and
  `scene_mission_conditions` readers): 234 events, each with a start-volume program. For an
  ordinary event the program is its second map notification's program plus the event's copy-set union (e.g.
  sprint_race_007: start volume 124 and notification 194). Its first notification adds
  `RepLevel in [minimum, 99] OR (mission complete AND NOT prestige)`: sprint_race_042 notification
  146 minimum 999 or patch3_mission_12 complete; circuitrace_019 notification 13 minimum 999 or
  patch3_mission_10; drag_race_005 notification 43 minimum 32 (no mission).
- OBSERVED (official mro-easy, P participant 377, REP level 23, world.json of
  ref-mro-3f39bf73-56722cea): at 2866.777-2867.180 s (after the map travel; also 2831.578-2831.879)
  the host sent `[scene, P] m0 a37` on 93 of the 99 ordinary start volumes and on none of the 94
  narrative and 41 prestige ones. Among them: sprint_race_042 (scene 341 s135), circuitrace_019
  (342 s6), drag_race_004/005, all patch-3 events. Over the whole session (0-2899 s) it never
  enabled their level notifications (146, 13, 43, 16, 205, 91: no `m0 a5` on those
  serializers), so those events were not visible, yet their start volumes were held. The six
  ordinary volumes not subscribed (circuitrace_015, driftcontest_028, drifttrial_027,
  sprint_race_030, sprint_race_035, time_trial_020) are the ones whose program fails on the
  account's active story missions.
- OBSERVED, the answers: P's reports of circuitrace_019 (2982.187) and sprint_race_042 (467.222) got
  filters 7127/7128 at 2982.606 and 2070/2071 at 467.344 (proposal
  `recorded-volume-reports-in-a-replay.md`).

## Measured (round 36)

Our server, before: start areas only for visible events, so the -mro-account TT case (level 23)
held 184 of the official start volumes and missed 65 (all of the above hidden ones; the drift
trains, gymkhanas and time attacks are families this server does not prepare). See the lane
report for the keyed rows after the change.

## Not built

- Families the server does not prepare (drifttrain, gymkhana, timeattack): no catalog content, so
  no start area; officially their start volumes are held too (drifttrain_015/018 answered at
  2989.782 / 2925.678 in the TT window).
