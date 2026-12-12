# The police siren switch (Siren flag 0)

Proposed for the owner's approval as a rule for the DRAFT `specs/police/police-siren-warnings.feature`
(or a new police-siren feature): the persistent siren the CopAudioInterface switches, beside the
warning pulse PUR-TRG-SIR-001 already covers. Built by round 37, lane siren (#409, owner live
blocker: silent police sirens). Until a decision is made the tests cite this proposal, not a
scenario. Follows the siren section of `police-car-body-meshes.md`.

Labels: TRACED (client image address, runtime overlay mapped at 0x1430e1000), OBSERVED (capture,
world seconds), READ (file), RAN (script and output), INFERRED.

## Proposed rule (implemented on the lane branch)

- When the pursuit activates (mode field 12 true, the `[36]` row), every cop on the mode's
  participant list, the final state's left out, gets `Siren { flags: [Some(true), None],
  trigger: false }` on its car in the activation's send.
- A cop added to the mode after the activation gets the same switch at its add.
- A cop the mode removes while its car stays (a ChaseInterface drop) gets `[Some(false), None]`,
  even when its flag was already off; a cop whose participant goes gets none.
- Nothing switches the siren on before the activation; a pursuit that never activates sends no
  flag 0 true. The car's state keeps the flag.

Server: `crates/server/src/pursuit/session.rs::Session::audio_tick`, `take_siren_switches`,
`join_cop`, `leave`; `crates/world/src/replication/players/vehicles.rs::Players::set_ai_siren`;
the drain in `crates/server/src/net/players/pursuits.rs` after the send's carriers. Tests:
`pursuit/session/tests/siren.rs` (5) and `net/players/pursuits/tests/siren.rs`
`the_activation_switches_the_initiating_cops_siren_on_in_its_send` (decoded from the wire).

NOT MODELLED: the component's suppression byte `+0x19a` (below), and switches by the other
callers of the setters (the AI director's urgency paths E965/E966).

## What the client does with flag 0 (TRACED)

The vehicle's Siren field is the host's ServerSirenComponent state:

- Host write, update 0x144734470: dirty bit 1 writes byte `+0x199` (wire `flags[0]`), bit 2 writes
  byte `+0x198` (wire `flags[1]`), bit 4 is the payload-free pulse (`trigger`). Creation
  0x144738830 writes the RPC, then `+0x199`, then `+0x198`.
- Host switches: turnOnSirens 0x144737c60 sets `+0x199 = 1`, turnOffSirens 0x144737bf0 sets it to
  0, toggleSirens 0x144737ad0 flips it; each marks dirty bit 1 and does nothing while byte `+0x19a`
  (not replicated) is set.
- Client read, update 0x144338ba0 and creation 0x14433cc00 (ClientSirenComponent, vtable
  0x1421e7248, constructor 0x144335460): a present `flags[0]` that goes false to true calls
  0x14433daf0, true to false calls 0x14433da20, and the value is kept at `+0x2d8`. 0x14433daf0
  fires the component's "sirens on" output to its linked entities; 0x14433da20 fires "sirens off".
  These two functions have no other direct call or stored pointer in the overlay (RAN `xref.py`:
  only 0x144338bdd, 0x14433cc4d and 0x144338bf2, 0x14433cc61); a computed call was not searched. `flags[1]` goes to `+0x2da` as a property change.
  The pulse fires a separate one-shot event (0x144338c3b).

So a police car's continuous siren starts on the client only when the host sends `flags[0] = true`
in a creation or an update. A car whose flag stays false never starts it. Our server never sets
it (OBSERVED below), which matches the owner's silent sirens.

## When the official host sets it (OBSERVED)

Official outlaw-drag decode (`cache/scratch/post-prologue/grounding/police/decodes/outlaw-drag/
world.json`). RAN `cache/scratch/post-prologue/r37/siren-lane/work/scan_events.py` (one pass, host
rows: creations, deletions, entity and police-vehicle fields, logic messages) and
`lifetimes.py` (each police car's lifetime, participant, actor goals, siren and searchlight
records). Results: `siren-lane/work/drag-lifetimes.txt`, `drag-modes.txt`, `fam-2259.txt`,
`chassis.txt`, `chassis2.txt`.

Initiating cop 2257 / actor 2258 / car 2259 (drag ep2, mode 2381):

| world s | row | host sends |
| --- | --- | --- |
| 808.280 | 40637 | creation: Siren `[false, false]` with pulse, searchlight off, LookForLawbreakersGoal |
| 823.681 | 41422 | mode 2381 created, participants [2257, 401]; cop goals ChaseTargetGoal(401) + LookForLawbreakers; siren pulse only |
| 829.481 | 41730 | siren pulse only |
| 832.583 | 41887 | mode Fire [36] (activation) and [60, 61, 63, 64]; car 2259 Siren `[Some(true), None]`, no pulse; no change to the cop's participant, actor or goals |
| 874.284 / 874.483 | | Search goals; searchlight on |
| 875.883 / 875.982 / 876.084 | | pulse; ChaseTargetGoal again; searchlight off |
| 978.080 / 978.280 | | Search goals; searchlight on |
| 992.083 | 50285 | car deleted, flag 0 never cleared |

Every one of the 119 police cars (RAN `lifetimes.py`):

| group | cars | flag 0 |
| --- | --- | --- |
| never given a ChaseTargetGoal and not created with flag 0 | 104 | never |
| chasing in a pursuit that never activated (mode 2091) | 2064 | never; explicit `Some(false)` when its goals were cleared at 793.784 |
| initiating cop of drag ep2, host sends its Chassis physics | 2259 | at the activation datagram (above) |
| starts chasing player 93, host sends its Chassis physics | 3576 | in the datagram of its ChaseTargetGoal, 995.184 |
| created with flag 0 (chasing players 17, 7641, 181 or no goal linked), no host Chassis | 4967, 6488, 976, 1367, 1972, 3528, 5337, 5433 | in the creation record |
| chasing the local player 401 in activated modes 4602 and 6328, no host Chassis | 4515 (initiating cop of 4602), 797, 1162 | never; no pulse either after creation |
| chasing player 17, no host Chassis, deleted after 15 s | 4627 | never |

The earlier statement that "the other cars of the same chases keep it false" needs this
qualification: in drag ep2 no other car was given a chase goal; 2259 was the only chaser.

The discriminating pair is 2259 and 4515: both are the initiating cop of the local player's
pursuit, both hold a ChaseTargetGoal from the mode's creation, both pursuits activate with Fire
[36]. 2259 gets flag 0 at activation; 4515 never gets any siren field after creation. The one
difference found: the host sends Chassis physics updates for 2259 (100 per 10 s, 808 to 992 s)
and none for 4515 (RAN `chassis_counts.py`). Our client reports movement samples for both.

## Our server (OBSERVED)

Replay `r37/race-glass/run1/won-circuit-005-nar-chase-after-finish/decoded.json` (server
fd3e6532, research d9de9c99): car 338 gets 2,262 host Chassis physics updates, like 2259; every
police car's only Siren record is its creation `[Some(false), Some(false)]` with pulse. No pulse at
the chase start, no flag 0 at the activation, none afterwards (also
`r37/followups/spike-drag-siren-all-rows.json`, 18 cars).

## The host's setter (TRACED)

Callers of turnOnSirens 0x144737c60:

- 0x144608236 in 0x144607f70 (adds a target urgency, the path E965 named; called from the
  pending-pair drain 0x144616330 at 0x144616407). Its removal 0x1446093d0 turns the siren off
  (0x1446097d3).
- 0x144610474 in setSiren 0x1446103b0(group, cop, on). setSiren(true) is called by:
  - addCop 0x1446018c0 (from 0x1445f4caf and the callback 0x144609a10): the first cop added is kept
    at `+0x1d8` with state `+0x1e0 = 1`; every cop is appended to the list `+0x1b8`; then, if the
    group's Boolean read through 0x1433ca9f0(`+0x1a0`, Boolean type) is false, the cop's siren
    goes on.
  - the group tick 0x144615d20 (from the manager loop 0x14460e8e0): when that Boolean is false and
    the previous tick saw it true (`+0x1b0`), every listed cop's siren goes on; `+0x1b0` keeps the
    Boolean.
  - setSiren(false) on a cop's removal from the group (0x144609dd0).
- turnOffSirens is also called at 0x1446162c5 (a per-cop list tick 0x1446161a0).

Drag ep2 fits the group path: 2259 joined at the mode's creation while the Boolean was true (no
siren); field 12 went true on the activation walk, the Boolean false, and the tick turned on the one
listed cop in the activation datagram. 3576 joined a group whose Boolean was already false
(INFERRED: its pursuit, of player 93, is not replicated to this client).

## The gate (TRACED by the integrator's lane, `r37/followups/pursuit-siren-activation.md`)

The group is the CopAudioInterface. Its input -1273271771 (0x14557b190 returns
`0xc390a20f - 0x0f7537ea`) is fed by the escape mode graph's server `Not` from the escape state's
field 483901375, the replicated mode field 12 (`gameplay_cops_gamemodes_escapegamemode.graph.txt`
lines 207 and 208). This lane's own reading agrees on the addresses: constructor 0x1445f9200
starting `+0x1b0` at 1, getter 0x1433ca9f0, tick 0x144615d20, add 0x1446018c0.

## Still open

1. The group's class name and the data field behind its Boolean were not read by this lane; the
   integrator's trace above names the input and its source.
2. Why the host never switches 4515, 797 and 1162 in activated pursuits: no flag 0 true at the
   activation, and no `[Some(false), None]` when 797 left the chase for wandering (1942.190),
   though the setter marks the value dirty unconditionally. Both fit the suppression byte
   `+0x19a` being set on those cars (each setter returns at once); what sets it is not traced.
   The observed correlation is the absent host Chassis for those cars. Our server publishes every
   cop's Chassis (car 338: 2,262 updates), the 2259 case.
3. The siren's audio and lights on the Windows client: the client's on/off handlers fire the
   component's output events (above); the linked sound and light entities were not traced. A
   live check is still needed.
4. Review (2026-12-12, independent re-scan of every vehicle Siren update in the outlaw-drag
   `world.json`, 203 records on 119 cars; matches 2259 row 41887 at 832.583 `[Some(true), None]`
   without pulse in the `[36]` datagram, and the eight creations with flag 0):
   - Car 3576's add record at 995.184 is `[Some(true), None], trigger: true`: flag 0 together with a
     pulse. The rule's late add sends flag 0 without a pulse; the pulse is the separate mask 4
     (the replay sends no pulse at a chase goal either, above). Not modelled.
   - The drop rule is INFERRED, not traced: the removal 0x144609cd0 (setSiren false at
     0x144609dd0) has no direct call or stored pointer in the overlay (RAN `xref.py`), and car
     2064's off at 793.784 is 0.296 s before mode 2091's deletion (794.080), so it does not tell a
     ChaseInterface drop from the mode's end. Our server sends no off when a pursuit ends while
     its cars stay.
   - Five bundle-177 cars of participant 78 / actor 117 (no chase goal) get `[Some(false), None]`
     about every 100 ms for most of their lifetime: 3266 40 records (954.680 to 958.581), 3326 31
     (965.581 to 968.580), 3210 3, 3180 1, 4525 1. This fits a per-tick caller of turnOffSirens
     (0x1446162c5 in 0x1446161a0, INFERRED); it is not modelled and does not switch a siren on.
