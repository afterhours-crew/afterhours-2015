# The REP level achievement calls beside the score keeper calls

Proposed for the owner's approval as an addition to `specs/rep/levels.feature`, which is
unchanged; no APPROVED scenario states this call today. Until a decision is made, no test cites
a scenario for it; the tests cite this proposal.

Labels: TRACED (address in the client image, base 0x140000000), OBSERVED (capture, world time in
seconds), READ (file and line, or asset and object), RAN (script and output), INFERRED,
CONSTRUCTED.

## Proposed rule (official behaviour)

```gherkin
  Scenario: A REP gain at REP level 10 or above tells the game the level achievement again
    Given a player whose REP level is at least 10
    When the server tells the game a REP total or category total that grew
    Then directly before it the server tells the game the "Reach REP level 10" achievement
    And the achievement is named for the player, with its flag clear

  Scenario: A REP gain below REP level 10 names no level achievement
    Given a player whose REP level is 9
    When the server tells the game a REP total that grew and leaves the level at 9
    Then the server names no level achievement

  Scenario: The REP gain that reaches level 10 names the achievement
    Given a player whose REP level is 9
    When the server tells the game the REP total that makes the level 10
    Then directly before it the server tells the game the "Reach REP level 10" achievement
```

On the wire: before each score keeper call (`m0`, the running total and the amount) whose amount
is not zero, one call `m0` on the gameplay scene's achievement manager for every installed bound
the participant's REP level has reached, in the calculator's order. The level is the one that
keeper call's Total gives. The call's references are the scene and the participant's Player; its
arguments are the AchievementData's asset reference (mode 2, the gameplay registry's bundle, the
12-bit flat index) and one flag bit, 0.

## Evidence

- TRACED: the host's sender `0x14468c450(manager, player, asset, flag)` looks the asset's record
  up, clears a set flag unless the record's field `+0x38` is 4, and sends the manager's first
  proxy, `ServerEvent::awardAchievement` (name 0x1422cfce8, proxy at `manager+0x1a8`). The entity
  event handler `0x14468d2a0` calls it on the event `0x3d8955e3` with the participant's player and
  the entity's asset.
- TRACED: the client manager registers method 0 with the handler `0x144206f00` (init
  `0x14420ac10`); its delegate `0x144209e10` reads one reference (the player), one data reference
  (`0x143770940`: 2 bits mode, 11 bits bundle, a ranged index) and one bit. With the flag clear
  the handler adds the achievement to a list unless it is there already, so a repeat changes
  nothing.
- READ (installed `gameplay/scoring/replevelcalculationlogic`): four `AchievementEntityData`
  (#33 to #36), each the server target, event 1032410595 = `0x3d8955e3`, of one
  `CompareIntEntityData` output 2088727237: #41 (B 10) to #36, #39 (B 25) to #34, #40 (B 50) to
  #33, #38 (B 70) to #35. Each compare's A is `SyncedIntEntityData` #2. Their In is fired by
  `EventSplitterEntityData` #46 in the order #41, #39, #40, #38, which five
  `PropertyChangedEntityData` (#23, #25, #27, #28, #30) feed, and by a sixth (#26) directly in the
  order #40, #41, #39, #38.
- READ (installed gameplay registry): 47 `AchievementData`; index 6 is
  `gameplay/achievements/reachreplev10`. The asset range is the one phone messages use
  (`crates/content/src/messages.rs:7-13`).
- OBSERVED, three official drift trials (mro-easy DriftTrial_023_NAR 373 to 478 s and 025_NAR
  1,999 to 2,127 s; manu-easy 746 to 1,209 s; RAN the lane's `achrule.py`): every keeper call
  `m0` with an amount is preceded by exactly one manager call with bundle 1, flat 6, flag 0: 30 of
  30, 33 of 33 and 59 of 59 (122 of 122). 113 are directly before the keeper call in the same row;
  for 9 the row boundary or one other call lies between them. None of the 133 keeper calls with
  amount 0 has one. The keeper selector's method 2 (4 calls) has none.
- OBSERVED, the crossing (spike-easy): at 1,581.509 s four keeper calls carry amounts at the Total
  204,223 (level 9) and no manager call is sent; at 1,581.581 s the level call carries 10, then
  the manager call precedes the Total call 213,223 (amount 9,000) and the Total call 214,223
  (amount 1,000). READ the installed thresholds: level 10 starts at 210,098.
- OBSERVED: the three bits after the flag are the call's byte alignment and are not zero in the
  recording (000, 010, 011, 100, 101, 110 and 111 occur). The server writes zeros. Unexplained.

## What the server does

`crates/content/src/achievements.rs` reads the bounds, their splitter order, each bound's flat
index and the manager's scene serializer. `PlayerListener::achievement_calls`
(`crates/server/src/net/players/scoring.rs`) puts the calls before each keeper call with an
amount, in a bank's keeper group and in a finish's grant calls. The manager's selector is read
from the live scene's serializer.

Not built, and not in the scenarios above:

- The level bounds 25, 50 and 70 are sent by the same rule from the installed wiring; no official
  run at such a level was read (INFERRED). For the keeper the sixth changed-property node watches,
  the installed order of the bounds differs (#40 before #41); which keeper that is was not read,
  and the server uses the splitter's order for all six.
- The official host also sends the manager call for other achievements: flat 44
  (`winanyeventtunedcar`) once in an event's result row and flat 31 (`win3eventsinarow`), from
  the achievement logics. The server sends neither.
- The official call's place when the row is split: the server always puts it directly before the
  keeper call.
