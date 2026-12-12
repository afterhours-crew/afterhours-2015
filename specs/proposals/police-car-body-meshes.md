# A police car's body meshes

Proposed for the owner's approval as a new scenario in the DRAFT
`specs/police/dispatched-police-cars.feature`. That file's PUR-CAR-MODEL-001 says the racer sees
each officer "in the assigned police car with its siren and searchlight fitted"; no scenario says
which mesh variant each slot of that car selects. Built by round 37, lane livechase (#409, owner
Windows live blocker: police cars with visibly missing doors and lights). Until a decision is made
the tests cite this proposal, not a scenario.

Labels: TRACED (client image address), OBSERVED (capture, world seconds), READ (file or asset),
RAN (script and output), INFERRED, CONSTRUCTED.

## Proposed scenario

```gherkin
  # Server: crates/world/src/replication/vehicle/mesh.rs::State::select_first_variants,
  #   crates/server/src/vehicle_content.rs::Content::construct_with_overrides
  # Evidence [OBSERVED]: 253 of 253 official police car creations (Crown Victoria and Charger) in
  #   the outlaw-drag, outlaw-medium-long and outlaw-medium-short decodes select variant 0 in
  #   every mesh slot and name one shared parts asset.
  @PUR-CAR-MESH-001
  Scenario: An officer's car shows every body part of its model
    Given the district assigns a Crown Victoria to one officer and Chargers to two others
    When those officers enter the racer's view
    Then every mesh slot of each officer's car selects its first variant
    And the car names one shared parts asset
```

## Evidence

OBSERVED, official decodes (`cache/scratch/post-prologue/grounding/police/decodes/<capture>/
world.json`, PROBE_STATE). RAN `cache/scratch/post-prologue/r37/livechase-lane/b-siren/
scan_mesh.py` (every Vehicle record carrying a MeshCustomization: time, id, creation flag,
catalog, assets and indexes):

| capture | Crown Victoria creations (catalog 3417 x 26, 38 slots) | Charger creations (3417 x 28, 40 slots) | slots not 0 | assets |
| --- | --- | --- | --- | --- |
| outlaw-drag | 86 | 33 | none | [165] |
| outlaw-medium-long | 97 | 32 | none | [165] |
| outlaw-medium-short | 3 | 2 | none | [165] |

The same captures' non-police cars do leave slots unselected (-1): 469 of 6,172 slots of the
identified rivals and racers in outlaw-drag, single-variant and multi-variant slots alike. The
rule is the police car's, not a general one.

OBSERVED, our server before this change (RAN the decoder with PROBE_STATE over
`cache/scratch/post-prologue/r37/gymvol-lane/run1/won-outlaw-01-stage/wire/world-flow.tsv`,
`scan_cops.py`): all 44 police car creations (Crown Victoria) carry index -1 in 30 of 38 slots;
only the four rim slots and the four slots after them are 0. Every other component matches the
official Crown Victoria creation field for field (parts all 0, siren `[Some(false), Some(false)]`
with trigger, searchlight off, paint "GHOST" [[26, 26, 26], [0, 0, 0]], both palettes, wrap value
-1, assets [165]).

READ, installed content (the run's prepared `vehicle-profiles.json` and `vehicle-parts.json`):
the Crown Victoria Police Interceptor's item (`e09d5124cf5d3ce15966c96d8c7eb661`) has four sub
items, its rims and tires. 26 of its 38 mesh components have a single variant whose GUID no
vehicle-parts mesh input names: they are the model's fixed body meshes. The server's mesh state
starts every slot at -1 and selects a variant only for an installed item that names it, so those
26 slots, and the brake disc and caliper slots the police car has no item for, stayed at -1.

INFERRED: index -1 tells the client the slot has no mesh, which fits the owner's report of
police cars with visibly missing doors and lights (session `cd24f46c`, 2026-12-12). The client's
mesh consumer was not traced.

## Not proposed

The siren. Official outlaw-drag (RAN `scan_siren.py`): flag 0 of the Siren component goes true
on 10 of the 119 police cars created in the capture: car 2259 (initiating cop 2257) in the SAME datagram as drag ep2's
activation, row 41887 at 832.583 s (corrected 2026-12-12: the first scan stamped it with the previous row's clock, 832.571 s); car 3576 at 995.184 s, 3.2 s after its creation; eight cars created with
`[Some(true), Some(false)]` (1233.786 to 2523.898 s). The other cars of the same chases keep it
false, so flag 0 is not "a chasing officer's siren". What sets it, and what the client plays or
lights from it, is not traced. Our server never sets it. No rule is proposed until the setter is
traced.

Siren follow-up (2026-12-12): the replay's corresponding cop 336 / car 338 never sent any later siren field across the whole
verified in-race escape. Trace the switch from the official initiating cop 2257 / car 2259 at its activation (row 41887) and
its client effect before proposing a rule.

Lane siren (2026-12-12) traced the client effect and the host's setter and proposes the rule in
`police-siren-switch.md`. In drag ep2 2259 was the only car given a chase goal, so "the other cars
of the same chases" above were not chasing. The client starts a car's continuous siren only when
flag 0 goes true (TRACED). The rule (activation, late adds, removals) is proposed there; the cops
the host never switches (4515, 797, 1162) remain open.
