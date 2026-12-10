# What moves a racer's car on the host between two movement samples

Evidence for the open point of the draft file `specs/police/pursuit-offences.feature` "which of the
racer's reported positions and speeds the host holds on each update", and for the research pursuit
specification section 11.65 (items 5 and 7: the opening walk of `won-outlaw-02-stage`, ours 436739,
recorded 436733..436736; since the decision of 10 December 2026 compared with the official solo
opening 436738..436739, `pursuit-opening-solo-official.md`). No scenario text is proposed and nothing
in a `.feature` file was edited.
The server is unchanged by this proposal.

Labels: TRACED (address read in the flat client image, base 0x140000000), OBSERVED (capture and
row), READ (file:line), RAN (script and output), INFERRED, CONSTRUCTED. The listings are in the
private workspace under `cache/scratch/post-prologue/lane-owalk/trace/` (`trace-receipt.txt`,
`placement-receipt.txt`, `srvphys-ctor-1441c72e0.txt`, `creator-143accb40.txt`) and the table of
section 4 under `lane-owalk/capture/` (`of_table.py`, `of_table.tsv`); round 26b's listings and scans are under `lane-owalk/r26b/`.

## 1. Result

The question asked was: does the vehicle entity's transform advance between movement samples on the
host, and does the road query read it one walk behind the sample?

- The route by which a physics step writes a body's pose back into its component is switched off for
  the host's race vehicle (TRACED, section 2). A physics step therefore cannot move the racer's car
  entity between two samples through the body listener.
- One writer of the entity's root transform slot (the slot the road query reads) was found: the
  vehicle entity's virtual slot 26 hands the first body's transform (that body virtual `+0x168`
  returns the pose is INFERRED) to the generic setter, which copies it into the root slot only when
  bit 22 of the entity's `+0x18` is clear (TRACED, section 2 item 7; whether that bit is clear for
  this entity was NOT read). What calls that slot, and when, was NOT found in round 26 (see the round 26b bullet below), nor whether the body moves in a physics
  step. So the question is narrowed, not settled: "the transform advances between samples"
  (explanation B of the round-19 plan) is excluded for the listener route, still possible through
  that pull, and the lag of the read (zero or one walk) was still open after round 26 (round 27,
  section 2c, traced the schedule of the pull: zero lag for the road query, with the read of the
  samples applied in its own tick INFERRED).
- Round 26b (section 2b): the root slot's index is written at allocation and no later write of it
  was found by a heuristic scan (INFERRED fixed, item 3), so the lag is a question of schedules only
  as far as that scan goes; all seven root-writer sites are read; client code and two unidentified
  functions were found to set bit 22 (its value for this entity is INFERRED clear, not read); a RigidBody keyframes a keyframed body
  toward a near sample but places any other body at once, and its `+0x168` returns the body's
  transform (TRACED for that class); and in all 57 player-car blueprints read, the host creates only the chassis
  body whose MotionType is Dynamic (READ data, INFERRED realm mapping), so the host places the
  chassis at each sample at once, unless the vehicle component's init switches it to Keyframed,
  which it does when the chassis's userData nibble is `0x10` (TRACED chain, nibble not read in round 26b, `0x10` in round 27; item
  8). The root is pulled by the vehicle component's slots 25 (init) and 41 (item 8). Who calls slot
  41, where the unpack runs against the physics step and the userData nibble were NOT read in round
  26b; round 27 read all three (next bullet, section 2c).
- Round 27 (section 2c): a movement sample is unpacked in the server tick's receive step, before
  the simulation tick; the chassis userData nibble is `0x10`, so the vehicle component's init makes
  the chassis keyframed (record flag `0x4`); and the root is pulled in pass 1 by the vehicle
  entity's own update manager, which runs after the drift, physics, draft and burnout query
  managers and before the donut and road driving query managers (all priority 1, ordered by name
  hash). What is TRACED is that schedule: the pull runs after the physics step and before the road
  query in pass 1, a zero-lag schedule for the road and donut reads. That the road query therefore
  reads the pose of the samples applied in its own tick (explanation A of section 5) is INFERRED:
  it rests on the hknp step, which was NOT read (that the step carries the keyframed chassis to the
  sample, and the server's step length against the 1/30 s the keyframe velocity is aimed at), and
  on conditions not read: the entity's realm bit (bit 0 of `+0x18`), its bit 22 (the setter's guard
  of section 2 item 7), its bit 24 and its initial update state `+0x50` (the registration's gates),
  the gate of the keyframe switch `0x144a6a760` and the vehicle component's membership of the
  entity's `+0x1b0` component vector (section 2c items 3 and 4, all INFERRED). Whether a keyframed
  motion keeps its velocity on a step with no new sample (the hknp step) was NOT read either.
- Round 28 (section 2d): the initial update state `+0x50` is 0, so the constructor's call
  `0x14391d490(this, 1, 0)` passes the old-state return and stores state 1; it registers there only
  if the creation info already carried bit 24, which was not read. What is TRACED is the
  registration at init: `0x143919220` sets bit 24 (`0x143919225`) and tail-jumps to `0x143912190`
  with r8d = `[this + 0x50]` = 1 (`0x143919263..0x14391927a`), which slot 6 turns into interval 0
  for a new entry (section 2d item 8). The host's section clock runs on a 1/30 s grid at wall rate
  (OBSERVED; the step length and its tie to the simulation tick INFERRED, item 4); the solver's
  last sub-integration damps a motion's velocity by its properties entry with no motion-type test
  (zero damping for the keyframed id 2 is INFERRED: that table entry 2 is preset 2 was not read);
  the vehicle component's record lacks the fill's excluding flag `0x8000` from its construction,
  and the fill collects only top-level records of the block (that the component's record is one
  is INFERRED, item 3).
  Still INFERRED: bits 0 and 22 of `+0x18`, the fill's time against the
  component's construction, the keyframe switch's gate and whether a keyframed motion is in the
  solver's batches (the velocity setter's gate, record flag `0x2`, is traced to the body creation, with the
  created motion id's being other than 0 and no later clear INFERRED). Explanation A stays INFERRED and no server change was built.
- That does not move won-outlaw-02-stage: its recorded sighting is delivered on walk 436732, and
  from that walk on every input is on the road above 70 mph, so the case opens on 436739 under any
  pose rule (INFERRED from the tracker test, section 5). The gap is the sighting call no recording
  holds.
- No change of the server's pose rule (`Players::keyframed_pose_at`,
  `crates/world/src/replication/players/vehicles.rs`, read by `scoring::walk_road`) was made in
  this round: the zero-lag schedule of the road read is traced by section 2c (the read of the
  samples applied in its own tick is INFERRED, the Round 27 bullet above), and the change would move the road and donut
  inputs of every pursuit and donut case and does not move the failing case; it is named as the
  next change in 'Not built'.

## 2. The body listener of the host's race vehicle does nothing (TRACED)

1. The race vehicle component's init (`ServerRaceVehicleComponent`, vtable `0x142198508`, slot 38
   `0x1441c96a0`) calls the physics factory `0x1441c90f0` at `0x1441c9729`. The factory allocates
   (`0x1437a4b20`, `0x1441c9289`), runs the base constructor `0x1441c72e0` (`0x1441c92b5`) and then
   installs the vtables of `ServerRaceVehiclePhysicsComponent` (class info `0x143026a90`, getter
   `0x1441c8ce0`): primary `0x142198bd0` at `+0x00` and `0x142198e58` at `+0x20`
   (`0x1441c92ba..0x1441c92cb`). The class's own constructor `0x1441c7f40` installs the same pair
   (`0x1441c7f4a..0x1441c7f60`).
2. The base constructor `0x1441c72e0` is `PartPhysicsComponent`'s (primary vtable `0x142198948`,
   getter `0x143ae5320`, class info `0x142fdb2d0`). It sets `rdi = this + 0x20` (`0x1441c732d`) and
   builds each body's descriptor with that pointer as the body's listener: `[desc + 0xc8] = rdi`
   (`0x1441c7462`, creator `0x143acc990`) or `[desc + 0x100] = rdi` (`0x1441c7569`, creator
   `0x143accc30`). The creators register it: `0x143accb40`, called first by `0x143accc30`
   (`0x143accc3f`), passes `[desc + 0x100]` to the registration `0x143adb960` at `0x143accbf8`; `0x143acc990`
   hands its descriptor (`r8`) to `0x143acc520` (`0x143acc9a2`), which passes `[desc + 0xc8]` to it
   at `0x143acc901`. `0x143adb960` stores the listener in the vector at `[rcx + 0xf8] + (byte 2 of the
   handle) * 32`, at the handle's word (`0x143adb974..0x143adb9f3`); that it is the table the readers
   of item 4 find at `[[world + 8] + 0xf8]` is INFERRED (same shape, not followed at run time).
   The constructor then sets every new body to the entity's root slot transform
   (`0x1441c75b0..0x1441c75fa`, `0x143adc1b0`).
3. The listener is called through its vtable at call time, so after construction it dispatches
   through `0x142198e58`. Its slots 0 and 1 are both `0x143293240`, which is `ret 0`.
4. Slot 0 is what the sync loop `0x143ad6f90` calls for each moving body after a physics step
   (`0x143ad70b2..0x143ad7105`, the table at `[[world + 8] + 0xf8]`). Slot 1 is what `0x143ad6b30`
   calls straight after a direct body set (`0x143ad6bd6..0x143ad6c30`), the path the movement-sample
   unpack takes (`0x1441ca531` -> `0x1441cace0` -> `0x143ae9e90` -> `0x143adc1b0`).
5. The base class's own listener vtable is `0x14208f6a8`: slot 0 is `0x143ae84a0`, which first syncs
   the component's other bodies (`0x143ae8760`) and then computes a matrix from the body's pose and the
   parent's transform and writes it as the component's local transform (`0x143ae86c9..0x143ae86fa`,
   `0x1437a8530`); slot 1 is `ret 0`. `ServerRaceVehiclePhysicsComponent` replaces that table with
   the all-`ret` one. So the host's race vehicle is the case where a simulated body is NOT copied back
   into its component, and the only pose it receives from the network goes to the bodies.
6. The vehicle entity (`ServerRaceVehicleEntity`, class info `0x143023030`, whose getter sits in
   slot 0 of the vtable `0x14218d068`) answers the component-transform notification of `0x1437a8530` with slot 29
   (`+0xe8`) `0x1437a6470` and slot 30 (`+0xf0`) `ret 0` (`0x1437a85b1..0x1437a85f4`). The unpack's own
   call writes an identity local transform for the vehicle component (`0x1441cace0` -> `0x1437a8530`).
   With bit 22 clear, `0x1437a8530` then calls `0x1437a9200` (`0x1437a85d7..0x1437a85da`), which
   recomputes component transforms from the block (round 27: read only to its index arithmetic, it
   reads the root slot as a parent), entity slot 29 (`0x1437a85f4`: `0x1437a6470` jumps to the
   component's `+0xa8`, `0x1437a6f80`, which marks the record and its parents with `0x2000` and
   calls the owner's slot 27, `0x144168ed0`, `or byte [rcx + 0x638], 1`) and the component's `+0x98`
   (`0x1437a860e`: `0x143913100`, which sets record flag bits and goes on to `0x143913040`, which
   calls each child record's component `+0xb0`, not followed). None of the parts read stores to the
   root slot; `0x1437a9200` past its index arithmetic and the children's `+0xb0` were not read, so
   'does not write the root slot' holds only for the parts read. Round 27 found the pull's schedule
   another way (section 2c item 4).
7. The root slot is written by the generic setter `0x143920200`. It first tests bit 22 of the
   entity's `+0x18` (`0x143920204..0x143920216`); when that bit is set it copies nothing and
   tail-calls `+0xf0` (`0x143920218..0x143920222`), which is `ret 0` for this entity. Whether bit 22 is
   set for the host's race vehicle was NOT read, so the write below is conditional (section 2b
   item 2: client code and two unidentified functions were found to set it). When the bit is
   clear it copies the 64-byte matrix to `T + 0x10 + 32 * (byte [T + 9] + 2 * byte [T + 0xa])` of
   `T = [entity + 0x38]` (`0x143920228..0x143920263`) and, when bit 3 is set, notifies through `+0xe0`
   (`0x143920269..0x143920292`). The road query's reader indexes the same way
   (`T + 0x10 + 32 * byte [T + 9] + 64 * byte [T + 0xa]`, `0x1446a0bc8..0x1446a0be5`). What
   `byte [T + 9]` holds, and whether it changes between a write and the pass-1 read, was NOT read in
   round 26; it bears on the read lag as much as `byte [T + 0xa]` does (section 2b item 3: a layout
   constant). `0x143917fc0` jumps to the setter with
   `r8 = 0`. The vehicle entity's slot 26
   (`+0xd0`, `0x144168ef0`, pointer at `0x14218d138`) asks the component at `[entity + 0x60]` for its
   transform through `+0x118` and calls `0x143917fc0` with it (`0x144168ef8..0x144168f12`). For
   `ServerRaceVehiclePhysicsComponent` `+0x118` is slot 35, `0x143ae4b30`, which looks up the
   component's first body (`[this + 0x30]` handle 0, `0x143ad1420`, `0x143ad13c0`) and calls its
   virtual `+0x168` with the output buffer (`0x143ae4b3a..0x143ae4b7c`). That `+0x168` returns the
   body's pose is INFERRED from its use in the sync loop (`0x143ad70bd` feeds its output to the
   listener at `0x143ad7105`); the chassis body's class was not identified, so it was not traced on that class (round 26b traced it for class RigidBody, section 2b item 5).
   That `[entity + 0x60]` is this component is INFERRED: slot 28
   (`0x14416a390`) calls the component setter `0x143ae9e90` on the same field. So the root follows
   the chassis body whenever slot 26 runs and bit 22 is clear. Its callers were not found in round 26 (round 26b: section 2b item 8): the `+0xd0` calls read in the
   physics component manager (`0x143ae8922`, `0x143ae9515`, `0x143ae6bda`) and the entity core
   (`0x14391e4fb`) are made on components, not on the entity.

## 2b. Round 26b: the setter's guard, the slot index, the writers and the chassis body

Listings, scripts and scan outputs: `cache/scratch/post-prologue/lane-owalk/r26b/` (`d.sh` and `q.sh`
are radare2 on the flat image; the `.py` scans run with `uv run --offline`).

1. **Slot 26 has three overriders and no direct caller (TRACED, RAN).** In the 148 vtables whose
   slot 25 is the generic `0x14391d430` (`mov r8b, 1; jmp 0x143920200`), slot 26 is `0x143293240`
   (`ret 0`) in 145 (`slot26of.py`, `slot26-histogram.txt`). The three overriders are
   ServerRaceVehicleEntity (`0x144168ef0`), ServerVehicleEntity (`0x14399a5f0`, vtable
   `0x142032668`) and ClientVehicleEntity (`0x143858b00`, vtable `0x141ffe378`); each calls
   `0x143917fc0` (`xref1.txt`). `0x144168ef0` is held only by the qword at `0x14218d138`, and no
   direct call or jump reaches it (`xref.py`). The image has 394 indirect `call [reg + 0xd0]` sites
   (`scan_d0.py`, `scan_d0.txt`). Those read are calls on other objects, not on the vehicle entity:
   the physics component's own slot 26 `0x143ae8e40` after its slot 29 (`0x143ae8922`,
   `0x143ae9515`, `0x143ae6bda`, `0x143ae7b0b`; also on `[entity + 0x60]` at `0x1437e2680` and
   `0x14397e010`), component records (`0x14391e4fb`), objects with a `+0x1f8` test as the physics
   component's `0x143ae6540` (`0x1437ca9fd`, `0x1437bd75c`, `0x1439a516d`, `0x1439aaabc`),
   ServerVehicleEntity's own slot 40 `0x14399c880` (slot 25, then slot 26, at `0x14399c904` and
   `0x14399c91c`) and the list walks at `0x14416a1fe`, `0x1441657ee` and `0x144162ece`
   (`d0-sites-*.txt`, `d0-all.txt`). A function-level filter (RAN `fstart.py`, `tagfns.py` and
   `collectcls.py` over each site's function from its start to the site, `d0-fns.txt`, `d0-tags.txt`)
   finds none of the 394 functions naming ServerRaceVehicleEntity's or ServerVehicleEntity's class
   info, the pass runner `0x1437b2260`, the simulation tick `0x14391dd40` or the physics update
   `0x143af10e0`; 13 sites call `+0xd0` on entities gathered by the collector `0x143760690` by data
   class (`collect-classes.txt`: Cinebot controller,
   ComponentProxy, RaceVehicleEntityProxy, RaceVehicleAirRam, PersistentData, VehicleWeaponEntityProxy,
   WaypointsPresentationDataProvider and VehicleFilter data); whether RaceVehicleEntityProxyData
   creates or reaches the race vehicle entity was not checked. The start of a function is a heuristic
   (int3 padding). A second filter (RAN `voidfilter.py` over five instructions before and two after
   each site, `d0-ctx.txt`, `d0-void.txt`; a heuristic: `0x143b0d546` sets `rdx` earlier and passes) keeps 66 sites that set no argument register there and use no
   result, as a call of slot 26 would; besides those above, the ones read (`0x143786ef5`,
   `0x14378e432`, `0x143ab5d31`, `0x143b0d546`, `0x143b1dc23`, `0x143950cd9`, `0x1439df4ce`,
   `d0-sites-core.txt`, `d0-sites-phys.txt`) are calls on objects that are not this entity (a state
   field at `+0x68`, where this entity holds a vtable pointer; physics-side objects; float
   results), and the rest were not read. Tail jumps `jmp [reg + 0xd0]` were scanned too (RAN
   `scan_jd0.py`, 23 sites, `scan_jd0.txt`); of the three read (`jd0-sites.txt`), `0x143a1617c`
   forwards ServerCharacterEntity's interface slot (vtable `0x142046d08`) to its `[+0x60]` object,
   `0x1439951ce` jumps through an object at `[rbx + 0x1e0]` in ServerVehicleEntity code, and
   `0x1437a73ba` is the tail jump of the component helper `0x1437a73b0` (a first listing started
   mid-instruction and was misread as not code); the other 20 were not read. That helper is the
   caller of the vehicle entity's slot 26 (item 8).
2. **Bit 22 of the entity's `+0x18` (TRACED sites, INFERRED value).** The one setter that names it,
   `0x1437a8150`, sets it with `dl = 1` (`0x1437a8157`) or clears it with `dl = 0` (`0x1437a8167`)
   and tail-calls `+0xf8`. Its callers (`xref-bit22.txt`, `fstart-bit22.txt`) are the init (slot
   48) or deinit (slot 49) of client classes: ClientStaticModelEntity and ClientLadderEntity
   (`0x1437cbd70`, `0x1437cc5c0`), ClientStaticModelGroupEntity (`0x1437cc390`, `0x1437cc6c0`),
   ClientCharacterEntity (`0x1438416a0`, `0x1438418b0`) and ClientControllableEntity's deinit
   `0x143841970` (`xref-cc.txt`), plus `0x1438421f0` and `0x143843d00`, whose class was not
   identified. `0x143808090`
   (ClientWaterPhysicsComponent slot 117) sets it on its argument. `bit22.py` found no other
   immediate `or`, `and`, `bts` or `btr` of bit 22 on a dword at `+0x18` in the code range.
   ServerRaceVehicleEntity's init (slot 48, `0x144169540`) and deinit (slot 49, `0x144169600`) do not
   call `0x1437a8150`. The Entity constructor `0x14379df60` (vtable `0x141fd8b18`, class Entity)
   sets `[this + 0x18]` to the creation info's dword `+0x10`, with `0x2000` added when byte `+0x9c`
   is set and bit 9 from `+0x18` (`0x14379df78..0x14379dfd3`). So bit 22 starts as the creation
   info's flag and client code and two unidentified functions (`0x1438421f0`, `0x143843d00`) were
   found to change it; its value for the host's race vehicle
   (the creation info's flags) was NOT read. For client entities slot 30 (`+0xf0`) is `0x1437f78f0`,
   which itself writes the root slot (`0x1437f7901..0x1437f7934`) and then calls `0x1437fd640`; for
   ServerRaceVehicleEntity slot 30 is `ret 0`, so a set bit 22 would drop every setter write. That
   the bit is clear for this entity is INFERRED from that, not read.
3. **`byte [T + 9]` is a layout constant (allocation TRACED; constancy INFERRED from a heuristic
   RAN scan).** The entity allocator `0x1437a4ee0`
   places `T` behind the object (allocation plus the object size rounded up to 16,
   `0x1437a4f0c..0x1437a4f1a`, `0x1437a4f82`), stores it in the creation info's `+0xb0`
   (`0x1437a4f8d`) and writes the header once: `byte [T + 8] = 0`, `byte [T + 9]` = the type's
   `+0x50` count, `byte [T + 0xa]` = the type's `+0x58` count (`0x1437a4fa1..0x1437a4faa`).
   `byte [T + 8]` counts the 32-byte component records from `T + 0x10` (`0x14391de8a..0x14391deb7`,
   `0x14391e4ca..0x14391e4fb`), so `byte [T + 9]` is the record capacity and the root slot sits
   behind the records. `b9store.py` found no byte store to `[r + 9]` or `[r + 0xa]` through a
   register loaded from `[r + 0x38]` within the 32 bytes before (a heuristic scan). The scan misses
   stores through `T` reached another way: through a component's `+8` (`0x1437a8542`, `0x1437a73b0`,
   `0x14397e215`) or through the creation info's `+0xb0` (`0x1437a4f8d`); of the 35 paired
   `+9`/`+0xa`/`+8` byte-store sites `b9scan.py` lists (`b9scan.txt`), only the allocator's was read.
   So that the root slot is one fixed slot, that no index changes between a write and the pass-1
   read, and that the read lag depends only on when the writer runs, is INFERRED from that
   heuristic scan, not traced. That `[entity + 0x38]` is the `T` of `+0xb0` was not followed
   (INFERRED).
4. **All seven root-writer sites of `rootwrite_scan.txt` are now read (TRACED).** `0x143920236`: the
   setter (item 7). `0x14390fb7f`: in `0x14390fb20`, GameComponentEntity's constructor (vtable
   `0x14201aab8`), which copies the creation transform into the root slot once. `0x143aeab6e`:
   PhysicsProxyEntity. `0x1437a8681`: reads only (round-26 review). `0x1436e70f8`: in `0x1436e70f0`,
   slot 25 of DebrisCluster and ServerDebrisCluster. `0x1437f7906`: in `0x1437f78f0`, the client
   classes' slot 30 of item 2. `0x1438ff56e`: in `0x1438ff3d0`, called from
   ClientComponentTargetCameraCallback. For the host's race vehicle the root is therefore written at
   construction and afterwards, as far as this scan finds, only through the setter `0x143920200`.
5. **What a movement sample does to a chassis body of class RigidBody (TRACED).**
   - PartPhysicsComponent's constructor creates a part's body through `0x143acc990` when the part's
     body data has a class id in RigidBodyData's range (`0x1441c73b3..0x1441c73d8`, class info
     `0x142fd8690`), otherwise through `0x143accc30`. `0x143acc990` -> `0x143acc520` ->
     `0x143ac4af0`, which installs vtable `0x14208c448` (class RigidBody, `0x142fda610`) at
     `0x143ac4b30`. In all 57 player-car blueprints read it is (item 6).
   - The sample unpack passes a teleport flag of 0 all the way down: `0x1441cace0` calls
     `0x143ae9e90` with `r8d = 0` (`0x1441cad2f`), which keeps it in `r14b` (`0x143ae9eab`) and
     passes it as `r9b` (`0x143aea1fc`) to `0x143adc1b0`, which calls body `+0x170` with it as `r8b`
     (`0x143adc1cc..0x143adc1da`).
   - RigidBody `+0x170` (`0x143ad5440`): with flag 0, when the body record's flag `0x4` is set
     (`[rec + 0x58]`, record = `[W + 0x20] + 144 * index` with `W = [[body + 0x30] + 0xe0]`, `0x143ad5503`) and the
     target is within the squared distance `0x417d7249` (15.84 m², about 3.98 m) of the body's
     position (`0x143ad5509..0x143ad552f`), it calls `0x144a69b60(W, id, position, rotation,
     1/30)`, which sets the motion's linear velocity from the target position less the motion's `+0x00`, times the
     reciprocal of 1/30 (`0x144a69b86..0x144a69c63`; the rotation terms before it were not read in detail). The body is then not moved by the set (TRACED
     for this branch); that the next physics step moves it by that velocity is INFERRED (the hknp
     step was not traced). Otherwise it places the body (`0x144a68a60`) and, with flag
     `0x4`, sets its velocities from `0x142ca3090`, which reads as zero in the image (`0x144a69300`;
     round 28: the static initializer `0x14323d170` stores a zero vector there, `0x14323d1bc..0x14323d1bf`).
   - RigidBody `+0x168` (`0x143ad49f0`) returns the body record's transform
     (`0x143ad4a5a..0x143ad4a7f`), except when `(qword [rec + 0x88] >> 32) & 0xf0` is `0x30`: then
     `0x144a5ff30` computes it from the motion (`[W + 0xe0]` + 128 * motion id `[rec + 0x68]`):
     position plus the linear velocity (`+0x40`) times `t`, orientation advanced by the angular
     velocity (`+0x50`) times `t`, with `t` = float `[[[body + 0x30] + 8] + 0xe4]` times 1/30
     (`0x143ad4a2b..0x143ad4a4a`, `0x144a5ff4c..0x144a5ff9b`). A dword `+0xe4` is written by the physics update `0x143adc230` itself: `r14d` right after its first sync loop (`0x143adc7b6`) and, at its end, the update argument's `+0x1c` (`0x143adc97c..0x143adc980`); the simulation tick passes its own update argument to the physics update unchanged (`0x14391ddc4..0x14391ddcb`) and copies its `+0x1c` into the pass argument (`0x14391dd81`, `0x14391dd9d`). That this `+0xe4` is the one `+0x168` reads (`[[body + 0x30] + 8]` being the updated object), what `+0x1c` holds on the host, and which bodies carry the `0x30` kind were NOT read.
   - RigidBody `+0x200` (`0x143ad5d00`, the sync loop's skip test) is false only when the record's
     flags have `0x8` and not `0x1`. RigidBody `+0x220` (`0x143ad4d50`) acts only on a body with
     flag `0x2` (`0x143ad4db7`): with 0 (taking a car) it marks the body's entry `0xff` and, without
     flag `0x8`, queues its island (`0x143ad4de8..0x143ad4e6d`); with 1 (leaving) it clears the mark.
   - INFERRED, not traced against a symbol: the 144-byte body record, the 128-byte motion and the
     flags `0x1`, `0x2`, `0x4`, `0x8` match Havok's hknpBody and hknpMotion (static, dynamic,
     keyframed, active). Under that reading a keyframed chassis reaches a sample in the physics step
     after the unpack and keeps the velocity that set gave it until the next set; that a keyframed
     motion keeps its velocity across steps was not traced in the step.
   - For comparison, GroupRigidBody (`0x142fda7f0`, vtable `0x14208c178`): its `+0x170`
     (`0x143ad5280`) keyframes under the same call when the wrapper's byte `+0x140` is set and the
     target is within 5 m (`0x141fa2300` = 25.0 m²), and always stores the target in the wrapper at
     `+0x80..+0xb0` (`0x143ad53e9..0x143ad540d`); its `+0x168` (`0x143ad49c0`) returns that stored
     transform, so its pose read follows the sample at once.

6. **The race vehicle's chassis on the host is the Dynamic body (READ game data; TRACED code;
   INFERRED field mapping).**
   - `RigidBodyData.MotionType` is the enum Invalid 0, Fixed 1, Keyframed 2, Dynamic 3
     (`local/frosty-nfs16/sdk-dump.txt` lines 32329 and 32338-32343, EBX offset 224). The body
     creation `0x143aedd40` switches on the body data's `+0xf0` with exactly those cases
     (`0x143aede55..0x143aedf28`; 0 becomes 3 when the mass term is above zero, otherwise 1), so
     `+0xf0` is MotionType (INFERRED from the matching cases).
   - In the installed `vehicles/player/car_bmw_m2_2016/car_bmw_m2_2016` blueprint (RAN
     `tools/Inspect-FrostbiteContent.py ... dump`, output `r26b/dump-m2.json`), the
     RaceVehiclePhysicsComponentData (object 115) lists two physics bodies (lines 19239-19246):
     object 3, RigidBodyData, `Realm_ClientAndServer`, `RigidBodyMotionType_Dynamic` (lines
     9733-9817), and object 122, RigidBodyData, `Realm_Client`, `RigidBodyMotionType_Keyframed`
     (lines 19757-19841).
   - PartPhysicsComponent's constructor walks the component data's body list (`[r13 + 0x70]`,
     PhysicsBodies at EBX 96) and, when `dword [r12 + 0x10]` is 1 (`r12` is a constructor argument),
     skips a body whose `+0x20` returns 0 (`0x1441c7392..0x1441c73ad`). For RigidBodyData `+0x20` is `0x145431860`
     (`mov eax, [rcx + 0x18]`), the Realm field (PhysicsBodyData's Realm, EBX offset 12; INFERRED
     mapping), and `Realm_Client` is 0 (sdk-dump line 31451). That 1 is the server realm is INFERRED.
     So the host creates object 3 only: a Dynamic RigidBody. The same holds in all 57 player-car
     blueprints listed by the `racevehicle` name search (RAN, `r26b/cars-motiontypes.txt`, 57 of 57
     lines: one RigidBodyData `Realm_ClientAndServer` Dynamic and one `Realm_Client` Keyframed each);
     which car the MRO recording drove was not checked.
   - For a dynamic body the set's flag `0x4` test fails (INFERRED: hknp marks only keyframed
     motions so), so a movement sample places the chassis at once through `0x144a68a60` and leaves
     its velocity as it was. The keyframed route of item 5 is the client-realm body's, not the
     host's at creation (but see item 8: the vehicle component switches the chassis to Keyframed at
     init when its userData nibble is `0x10`). Between samples the host's physics step moves the dynamic chassis by whatever velocity
     and forces the host's own simulation gives it; the sample's velocity, which the unpack writes
     to the vehicle component's `+0x3a0` (`0x1441ca366`), was not found applied to the body: its two
     readers in `0x1441c0000..0x1441d0000` copy it into another state block (`0x1441c0400..0x1441c0452`)
     or address it in a state reset (`0x1441c1870`), and neither calls a body setter. The physics
     world also has a set with velocity, `0x143adbcb0` (body `+0x178`, RigidBody `0x143ad5050`), used
     by ClientRaceVehicleComponent's slot 102 (`0x1441a9360`) and by slot 38 of DestructionPhysicsComponent and the breakable-model physics components
     (`0x143ae9b70`); the host's unpack uses the set without velocity (`0x143adc1b0`).
     ServerRaceVehiclePhysicsComponent's primary vtable `0x142198bd0` has 81 slots up to the listener
     vtable at `0x142198e58`; only two point into the vehicle code at `0x1441c0000..`: the class getter
     `0x1441c8ce0` and `0x1441c7f40` (`q.sh 0x142198bd0 0x288`). Where the host's dynamic chassis gets
     its velocity between samples (forces from the vehicle component, or nothing but gravity and
     contacts) was NOT read.

7. **The unpack is a listener of an authoritative-component object (TRACED registration; caller NOT
   found).** The vehicle component's init looks up the object created from data class
   AuthoritativeComponentData (`0x14300c480`; `0x143750530`, `0x143757c20` at
   `0x1441c9760..0x1441c976c`), keeps it at `+0x3f0` (`0x1441c9774`) and appends the delegate
   {`0x1441ca2b0`, this} to that object's vector at `+0x98..+0xa8` through `0x144033650`
   (`0x1441c9781..0x1441c97a2`). The class ServerAuthoritativeComponent (vtable `0x14214b160`) frees a
   vector at the same `+0x98..+0xa8` in its destructor `0x14402fb00` (`0x14402fb40..0x14402fb61`);
   that the object is of that class is INFERRED from that match. The code that walks the vector and
   calls the unpack was NOT found in `0x14402c000..0x144040000` in round 26b. Round 27 found it: the
   interface slot `0x1440334e0`, reached from the connection's stream handler in the server tick's
   receive step (section 2c item 1).

8. **Who pulls the root, and the chassis switched to Keyframed at init (TRACED chain; two
   conditions NOT read).**
   - `0x1437a73b0` is a component helper: `mov rax, [rcx + 8]; mov rcx, [rax]; mov rax, [rcx]; jmp
     [rax + 0xd0]`. A component's `+8` is its owner's block `T` (`0x1437a8542..0x1437a8555`) and
     `[T]` is the owner itself (the allocator stores the new object there, `0x1437a4fc8..0x1437a4fd7`),
     so the helper calls the owner entity's slot 26, the pull of item 7. Its callers (RAN `xref.py`,
     `xref-1437a73b0.txt`): ServerRaceVehicleComponent's slot 25 `0x1441c9f70` (at `0x1441ca20e`) and
     slot 41 `0x1441c9e40` (tail jump at `0x1441c9e84`), and `0x143983b93`, `0x1439e5e79`,
     `0x1439e6be4`, `0x1438fbff3`, `0x1438fc05f`, `0x1441a8513`, `0x1441a8543` (not read). This is the
     caller of slot 26 that the scans of item 1 missed: a tail jump through `+0xd0` inside a helper.
   - Slot 25 (`0x1441c9f70`, `slot25-1441c9f70.txt`) sets the chassis body through `0x143adc1b0`
     with flag 0 (`0x1441ca1e9..0x1441ca206`), pulls the root (`0x1441ca20e`), ORs 3 into the bytes
     `+0x440` and `+0x441` (`0x1441ca213`, `0x1441ca21a`) and calls `0x1441caa90` with the physics
     component `[this + 0x408]` and 1 (`0x1441ca235..0x1441ca24a`). The entity's init helper
     `0x14391de80` calls slot 25 (`+0xc8`) of each component whose record has bit 8 of `+4`
     (`0x14391dea2..0x14391deb7`), and ServerRaceVehicleEntity's init calls that helper
     (`0x144169555`); that the vehicle component's record has the bit is INFERRED (round 28,
     section 2d item 3: the GameComponent constructor sets it, `0x14390faf3`).
   - `0x1441caa90` (`motionswitch-fn.txt`) copies the chassis's userData (body `+0x2c8`) into the
     body record's `+0x88` (`0x1441caab9..0x1441cab0a`). When that userData's nibble
     (`(dword [+4]) & 0xf0`) is `0x10` and body `+0x228` is not 1, it queues a motion-type command
     through `0x143adb8c0` (`0x1441cab12..0x1441cab9f`): motion 2 when its second argument is set
     (as slot 25 passes), otherwise 3. RigidBody `+0x228` (`0x143ad0ea0`) returns 1 for record flag
     `0x1`, 2 for flag `0x4` and 3 otherwise, which makes `0x4` the keyframed flag (TRACED, replacing
     the Havok reading of item 5). `0x143adb8c0` queues `0x405` for 2 and `0x504` for 3; the reader
     `0x143ad72f0` turns them into pending bits 5 and 4 (`0x143ad73b9..0x143ad7402`) and calls body
     `+0x230` with 2 for bit 5 and with 3 for bit 4 (`0x143ad74bd..0x143ad74eb`,
     `0x143ad7470..0x143ad749e`). RigidBody `+0x230` jumps to `0x143adb3f0`, not read in round 26b; round 27 read it: for
     motion 2 it sets record flag `0x4` through `0x144a6a760` (section 2c item 3). In the same branch (nibble `0x10`, `+0x228` not 1)
     `0x1441caa90` makes a second, direct call after the queue: `0x144a6a320(world, body index, edi,
     0)` (`0x1441caba4..0x1441cabaf`; `rcx = r15` the world `[body + 0xe0]`, `edx = ebx` the body
     index `[body + 0x58]`). `edi` is 5 when the second argument is set (`0x1441cab79..0x1441cab81`),
     otherwise 2, or `0x18` when the dword at `[rsp + 0x8c]` (the second userData read, through body
     `+0x2c8` at `0x1441cab55`) has flag `0x80000` (`0x1441cab5b..0x1441cab76`). `0x144a6a320` writes
     the body record's `+0x5c` (record `[world + 0x20] + 144 * index`) when it differs
     (`0x144a6a33b..0x144a6a341`) and then, with the fourth argument 0, calls `0x144a6b0f0(world,
     index)` and `0x144a68250(world + 0x450, world, index)` (`0x144a6a34a..0x144a6a365`). What
     record `+0x5c` means (INFERRED: a body quality or similar per-body setting) and what those two
     calls do was not read in round 26b.
   - So, if the chassis's userData nibble is `0x10` (not read in round 26b; round 27 read it as
     `0x10`, section 2c item 2), the host's chassis, created Dynamic
     (item 6), is switched to Keyframed when the vehicle component's slot 25 runs at the entity's
     init, and item 5's keyframed route applies to the host: a movement sample within about 3.98 m
     sets the velocity that moves the chassis to it in the next physics step (INFERRED), and, if a keyframed
     motion keeps its velocity across steps (INFERRED, not traced in the step), it moves on by that
     velocity until the next sample.
   - Slot 41 (`0x1441c9e40`) decrements the byte `+0x441` (floored at 0), calls `this +0xe0` and,
     when that returns 0, `0x14391aa00(this, 0)`, then tail-jumps to the pull (`0x1441c9e45..0x1441c9e84`).
     Its only reference is the vtable qword `0x142198650`. Of the 56 `call [reg + 0x148]` sites (RAN
     `scan_148.py`), 14 set no argument register in the five instructions before and use no result
     (`voidfilter148.py`, `c148-void.txt`). One of them, `0x14397c033`, is in `0x14397bfe0`, which
     takes a component record (`[record + 0x10]` is the component, as in `0x14391de80`), ORs `0x2000`
     into the record's `+8` and, when bit 3 of it is set, calls the component's slot 41
     (`0x14397c01a..0x14397c033`), then walks the record's children (`0x14397c07a..`).
     `0x14397e1f0` reaches it for a component's own record (`0x14397e203` -> `0x14397be40`, not
     read), and `0x14397e210` is called from `0x1436f5145`, `0x1439ac3fa`, `0x1439ac54d`,
     `0x143a15176`, `0x143a15433` and `0x1445f0dbb` (not read). So slot 41, and with it the pull,
     plausibly runs when the component's transform record is updated (INFERRED); when that happens
     against the physics step and pass 1 was NOT found in round 26b. Round 27: `0x14397e210` is also
     reached from the vehicle entity's pass-1 update `0x143a150c0` (`0x143a15176`), which makes the
     pull part of pass 1 of every simulation tick (section 2c item 4); the 'transform record update'
     reading above is superseded.

**What 2b settles and what it does not.** The slot index is fixed as far as a heuristic scan
finds (INFERRED, item 3), so the lag question is only about schedules under that reading. The root is pulled from the chassis by the vehicle entity's slot 26, which the
vehicle component calls at init (slot 25) and from its slot 41 (item 8). The chassis is created
Dynamic (item 6) and switched to Keyframed at init when its userData nibble is `0x10` (item 8, not
read); if it is, a near sample is reached in the physics step after the unpack and the chassis keeps
moving by that velocity between samples (explanation B, INFERRED persistence). The walk count still
needs: who calls the vehicle component's slot 41 and when (against the physics step `0x143af10e0`
and pass 1 of `0x14391dd40`), where the unpack runs against the physics step (item 7), and the
userData nibble. None is read, so no server rule follows from 2b. Round 27 read all three
(section 2c).

## 2c. Round 27: where the sample is applied, the userData nibble, the keyframed switch and the pull schedule

Listings, scripts and scan outputs: `cache/scratch/post-prologue/lane-owalk/r27/` (`d.sh` and `q.sh`
are radare2 on the flat image; `relxref.py`, `fstart.py`, `scan_imm.py`, `scan88.py`, `scan8c.py`,
`scancall.py`, `lea_scan.py`, `hashorder.py` and `qmgr.py` run with `uv run --offline`). TRACED
unless labelled.

1. **A movement sample is unpacked in the server tick's receive step, before the simulation tick
   (read iii).**
   - The server tick `0x143973570` calls `0x143aa3f30([server + 0x70])` at `0x1439735c2`, then the
     per-connection update `0x1439baa10` (`0x1439735dc`) and, later, the level update `0x1439724c0`
     (`0x14397363d`) that runs the simulation tick `0x14391dd40` (pass 0, the physics step
     `0x143af10e0`, pass 1; round-19 plan section 1.1) (`srvtick-143973570.txt`).
   - `0x143aa3f30` receives on its socket (`0x143a79840`, `0x143aa3f41`) and then, for each
     connection of its list at `+0x3ee0`, calls `0x143a9d530` and `0x143aa3620` on the connection's
     `+0x20` (`0x143aa3f65..0x143aa3f8c`). `0x143aa3620` takes packets one by one (`0x143a79690`,
     `0x143aa365b`), sets its bit stream at `+0x20` from each (`0x143aa36ad`) and calls slot 1 of the
     handler at its `+0x10` with that stream (`0x143aa3713..0x143aa3723`), until none is left.
   - The connection set-up `0x143a9f6a0` stores that handler at the connection's `+0x30`: either
     the connection's `+0x5f0` (`0x143a9f7c2..0x143a9f7c9`) or `+0x6e0`, a wrapper built over `+0x5f0`
     by `0x143a82970` (`0x143a9f727..0x143a9f77e`; the wrapper was not read, that it delivers inside
     the same call is INFERRED).
   - `+0x5f0` is a stream demultiplexer: `0x143a9a570` installs its vtable `0x14207ec98`
     (`0x143a9a5d1..0x143a9a5d8`), called from `0x143a9a6c0` (`0x143a9a6f3`), which ServerConnection's
     base `0x1439be9e0` calls (`0x1439bea16`; ServerConnection's constructor `0x14402eab0` calls that
     base at `0x14402ead8`). Its slot 1 `0x143aa2940` reads a bit mask and calls slot 1 of every
     registered handler whose bit is set (`0x143aa2980..0x143aa29a8`, `0x143aa29c9..0x143aa29f0`).
   - `0x144032760` registers the connection's `+0x26a0` with `+0x5f0` (`0x144032798..0x1440327a5`,
     through `0x143a9d310`). ServerConnection's constructor builds `+0x26a0` with vtable `0x14214a678`
     (`0x14402eb2b..0x14402eb41`). Its slot 1 `0x144032cc0` reads a 64-bit time, an int and a 6-bit
     count, and for each entry a 16-bit id, 4 bits and a 16-bit length; it finds the target in its two
     maps (by key, then by id) and calls the target's slot 2 (`+0x10`) with the stream, the time and
     the int (`0x144032e54..0x144032e64`).
   - The targets are ServerAuthoritativeComponent's interface at `+0x30` (vtable `0x14214b2e0`,
     installed by the factory `0x1440311c0` at `0x14403128d..0x144031294` beside the primary
     `0x14214b160`). The component's slot 25 `0x144032b50` adds `this + 0x30` to the manager at
     `[[0x142bf8590] + 0x70] + 0x40b0` (`0x144033560`); that manager's update `0x1440359c0` hands each
     to its owner connection's `+0x26a0` maps (`0x144030eb0`, `0x144035cb3..0x144035cc1`).
   - The interface's slot 2 `0x1440334e0` calls every delegate of the `+0x98..+0xa0` vector
     (`0x1440334fa..0x14403352a`, called as `fn(this, stream)`). The vehicle component registers the
     unpack `0x1441ca2b0` there (section 2b item 7). So the unpack runs inside the receive step of a
     server tick, before that tick's physics step and pass 1. That the racer's chassis samples are
     this stream's entries is INFERRED from the unpack being the delegate the vehicle component
     registers; the entry decoding was not compared with a capture.

2. **The chassis userData nibble is `0x10` (read ii).**
   - PartPhysicsComponent's constructor sets a userData pair once before its body loop: dword
     `[rsp + 0x38] = 1`, dword `[rsp + 0x3c] = 0x08080000` (`0x1441c7364..0x1441c736c`), and passes its
     address as the fifth argument of every RigidBody creation (`0x1441c74ad..0x1441c74c7`, through
     `0x143acc990` to `0x143acc520`).
   - `0x143acc520` writes the body record's `+0x88` at its end (`0x143acc90a..0x143acc951`): low dword
     the body handle, high dword `0x08080000` (bit 31 under a local flag, `0x143acc912..0x143acc917`,
     and bit 23 under a flag of the body's data, `0x143acc91b..0x143acc926`) with bits 4..7 replaced
     by `(1 << 4) & 0xf0`. So the high
     dword's nibble is `0x10` for every RigidBody this constructor creates, the chassis included.
   - RigidBody `+0x2c8` (`0x143ad3dd0`, vtable slot at `0x14208c710`) returns that `+0x88` qword
     (`0x143ad3dea..0x143ad3e24`); `0x1441caa90` tests its high dword (`[rsp + 0x24]`).
   - Other writers of a record's `+0x88` (RAN `scan88.py`, `scan8c.py`: stores through
     `[base + index * 8 + 0x88..0x8f]`, a heuristic that misses other address forms): the creators of
     other body classes (`0x143acb540`, `0x143acb870`, `0x143acd2d0`, `0x143ace220`, `0x143ace8a0`,
     each called once from its own wrapper), `0x1441caa90` itself (it copies the value back), and
     `0x143ada440`, a vtable slot (`0x14208b8f0`) whose object keeps the world at `[this - 0x18]` and the
     index at `[this + 8]`, not RigidBody's layout (`+0x30`, `+0x58`; INFERRED not the chassis);
     `0x143ac10f0`, `0x143aff570` and the functions at `0x143cf1be0`, `0x144258930`, `0x144258f70`,
     `0x144c90aa0`, `0x144c914d0` were not read. As far as these scans find, the nibble is still
     `0x10` when the vehicle component's slot 25 runs.

3. **The chassis is switched to Keyframed at init, and keyframed means record flag `0x4` (read iv,
   first half).**
   - With the nibble `0x10`, `0x1441caa90(physics component, 1)` queues command `0x405` (motion 2)
     and calls `0x144a6a320(world, index, 5, 0)` (section 2b item 8; the hi dword carries `0x80000`,
     but the second argument sets `edi` to 5 regardless, `0x1441cab79..0x1441cab81`).
   - RigidBody `+0x230` is `0x143adb3f0`. For motion 2 on a body whose record flag `0x1` is clear (a
     Dynamic body), it saves the motion's mass terms in a 0x30-byte block at `[body + 0xc8]`
     (`0x143adb760..0x143adb838`), calls `0x144a6b0f0(world, index)` (`0x143adb842`) and
     `0x144a6a760(world, index, 0.0)` (`0x143adb847..0x143adb850`). With a mass of 0,
     `0x144a6a760` clears the motion's `+0x20` qword (its inverse-mass terms), sets the motion's word
     `+0x36` to 2 and ORs `0x4` into the record's flags (`0x144a6a7c7..0x144a6a7ea`), then calls
     `0x144a6b0f0` (`0x144a6a7f1`). Those writes are gated: `0x144a6a760` first compares the
     motion's `+0x20` qword with zero (`0x1448778c0`, a compare that reaches `0x144834330`, called
     at `0x144a6a7c2` with length 8) and, with a mass of 0, skips all of them when it is already
     zero (`test eax, eax; je 0x144a6aa5c`, `0x144a6a7cc..0x144a6a7ce`). `0x143adb760..0x143adb850`
     does not zero `+0x20` before the call, so for a Dynamic chassis with mass the gate passes
     (INFERRED: its inverse mass is nonzero, not read for this body). For motion 3 the same
     function clears flag `0x4` (`0x143adb561`).
   - So the host's chassis carries flag `0x4` after the vehicle component's init (with the gate
     above INFERRED to pass), and a movement
     sample within about 3.98 m takes RigidBody `+0x170`'s keyframe branch: `0x144a69b60` sets the
     velocity that reaches the sample in 1/30 s and does not move the body (section 2b item 5).
   - NOT read (iv, second half): the hknp step (`0x143af10e0` -> `0x143adc230` -> the solver) for a
     flag-`0x4` motion: that it moves the body by that velocity in the next step, and whether the
     velocity is kept on a step with no new sample (both INFERRED from Havok's keyframed motions).
     Read so far: `0x144a69b60` ends by handing the computed velocities to `0x144a69300`
     (`0x144a6a098`), the same velocity setter the placement branch calls with zeros, and returns at
     `0x144a6a0c4` without storing any other per-sample state, so no expiry of the keyframe velocity
     is set up by the sample itself. The physics update `0x143adc230` was listed to its call sites
     (`physupd-143adc230.txt`). Its solve is a loop around `0x144a5e720([physics + 0xe0], ...)` that
     runs task batches named "physSolveSrv" on the server (`0x143adc5b0..0x143adc622`, the name
     chosen at `0x143adc5c3..0x143adc5e2`); `0x144a5e720` calls `0x144a65490`, `0x144a99bf0` and
     `0x144aa1da0` (`0x144a5e7b2..0x144a5e7df`), not read. What the solve does to a flag-`0x4`
     motion's velocity, and so whether it is kept on a step with no new sample, was not identified;
     that is the read still missing for item 5's last sentence. Where to read it: the solver's
     integration runs under the Havok timers "TtSubIntegrate" and "TtSubIntegrateLast" (strings
     `0x14247bc90`, `0x14247bca0`, loaded at `0x144f6139a` and `0x144f61402`), which call
     `0x144f4bc70` (`0x144f613f1`) and `0x144f4c970` (`0x144f614b1`) (RAN `strref.py`,
     `strref-solve.txt`, `subint.txt`); "TtPreSolve" is loaded at `0x144a654d2` in `0x144a65490`, the
     first call of `0x144a5e720`, and "TtPostSolve" at `0x144a65747` in `0x144a65700` (function starts
     by the int3-padding heuristic, `fstart.py`). None of these was read.

4. **The root is pulled in pass 1 of every simulation tick, between two groups of queries (read
   i).**
   - Entity update managers are made by `0x143913a60`, which picks a class by its fourth argument
     (0 to 3: vtables `0x14201b890`, `0x14201b8d0`, `0x14201b910`, `0x14201b950`,
     `0x143913c11`/`0x143913bab`/`0x143913b4e`/`0x143913ae6`) and passes that same number to the base
     `0x143750410` as the pass it registers in (`0x143750509..0x14375050e`, `0x1437ae450`). The
     base also stores a priority (`0x1437ac5d3`, `[mgr + 0x24]`), the factory's fifth argument, and
     a name pointer (`[mgr + 0x18]`, read as `[[type]]` from the type object the factory asks its
     first argument for through slot 0, `0x143913a86..0x143913a89`, `0x143750442..0x14375044f`).
   - Slot 2 of the pass-1 class, `0x143919f70`, calls each listed entity's slot 40 (`+0x140`) with
     the update's delta. It has two paths: when `[mgr + 0xc8]` is 0 it tail-jumps to `0x14390e5e0`
     (`0x143919f75..0x143919f8b`), otherwise it runs its own loop (`0x143919fa8..0x143919fde`). The
     factory `0x143913a60` always passes 0 there (`mov dword [rsp + 0x30], 0` at `0x143913ace`,
     `0x143913b36`, `0x143913b93`, `0x143913bf9`, the base's seventh argument, stored at `+0xc8` by
     `0x1437504f4..0x1437504fb`), so every factory-made entity manager, the vehicle entity's
     included, takes `0x14390e5e0`. That path walks the manager's 16-byte entries `{dword
     interval/scale, dword countdown, entity}` (`[mgr + 0xa8..+0xb0]`) and has a per-entity update
     interval gate (`0x14390e64c..0x14390e673`): when the entry's low 28 bits (the interval) are 0,
     or the update's kind `[delta + 0x10]` is 3, it calls slot 40 at once (`0x14390e65d`,
     `0x14390e663` -> `0x14390e6bc..0x14390e6e6`); otherwise it subtracts the update's word `+0xc`
     from the countdown and skips the entity's slot 40 while the countdown stays above 0
     (`jg 0x14390e6ec` at `0x14390e673`). The entry is written by the pass-1 class's slot 6
     `0x143755330` (vtable `0x14201b8d0 + 0x30`), the registration call of `0x143912190` below with
     `r8d` = the update state: state 1 is turned into interval 0 (`cmp r8d, 1; cmove ebx, r15d` with
     `r15d = 0`, `0x143755341..0x14375534b`; low 28 bits set from `ebx`,
     `0x1437553d3..0x1437553ec`). The constructor registers with state 1 (below), so the vehicle
     entity's interval is 0 and slot 40 runs on every pass-1 update. The pass-0, pass-2 and pass-3
     classes call slots 37, 43 and 46 (`0x14391a064`, `0x143919f40`, `0x143919eb1`).
   - ServerRaceVehicleEntity (vtable `0x14218d068`): slot 52 (`+0x1a0`, qword `0x14218d208`) is
     `0x1439931f0`, which calls the factory with priority 1 (`0x1439931f4`); the default wrapper
     `0x143913a30`, used by many other classes, passes 10 (`0x143913a34`). `0x143916990(entity,
     realm, pass)` makes the class's manager for a realm and pass through slot 52 when the class
     table (slot 53) has none (`0x1439169b0..0x1439169de`). Slot 40 (`0x14218d1a8`) is
     `0x144169760`, `jmp 0x143a150c0`, which builds an event carrying the delta and calls
     `0x14397e210` for each component in `[entity + 0x1b0..+0x1b8]` (`0x143a1511c..0x143a15176`).
     That ServerRaceVehicleComponent is in that vector is INFERRED: the vector is filled by the
     function `0x143a11b00` (the review's `0x143a11ad0` is the short function before it, which
     returns at `0x143a11afd`), which collects into a local vector, through `0x1439a1660` at
     `0x143a11c6d`, the component `[record + 0x10]` of every top-level 32-byte record of the
     entity's block `T` whose `+8` lacks flag `0x8000` (`0x1439a16a4..0x1439a16d0`; the walk steps
     `rsi += 32 * (byte [rsi + 3] + 1)` at `0x1439a177e..0x1439a1791`, skipping each record's
     descendants, as the round-28 review read) and copies them into `[entity + 0x1b0]`
     (`0x143a11c86..0x143a11d03`). ServerRaceVehicleEntity's slot 54 `0x144168f20` calls it
     (`0x144168f46`). Who calls slot 54 and when, whether the vehicle component's record lacks
     `0x8000`, and whether it is a top-level record of the block (its `byte [rec + 3]` structure),
     were not read.
     `0x14397e210` jumps to `0x14397bfe0`, which calls the component's slot 41 when bit 3 of the
     record's `+8` is set (`0x14397c02a..0x14397c033`); ServerRaceVehicleComponent's slot 41
     `0x1441c9e40` ends in the pull (section 2b item 8).
   - The entity is registered for passes 0, 1 and 2: `0x143912190(entity, realm, ...)` asks the
     entity's slots 36, 39, 42 and 45 (`+0x120`, `+0x138`, `+0x150`, `+0x168`) and, for each that
     returns true, registers the entity with the manager of that pass through `0x143916990` and the
     manager's slot 6 (`0x1439121aa..0x14391226b`; pass 1 at `0x1439121e1..0x143912204`). For
     ServerRaceVehicleEntity slots 36, 39 and 42 are `0x144c07e50` (`mov al, 1`) and slot 45 is
     `0x143f2bc00` (`xor al, al`). The entity's constructor `0x144167710` installs vtable
     `0x14218d068` (`0x1441677d4..0x1441677db`) and ends with `0x14391d490(this, 1, 0)`
     (`0x1441678e2..0x1441678ec`). `0x14391d490` has two gates before it registers anything. It
     returns at once when the old update state `[entity + 0x50]` already equals the new one
     (`cmp ecx, edx; je 0x14391d5ec`, `0x14391d4a2..0x14391d4a4`); the initial `+0x50` is INFERRED
     to differ from 1. Otherwise it stores the 1 as the update state (`[entity + 0x50]`,
     `0x14391d4b2`) and returns without registering for any pass when bit 24 of the entity's
     `+0x18` is clear (`mov eax, edi; shr eax, 0x18; test al, 1; je 0x14391d5e7`,
     `0x14391d4b5..0x14391d4bc`); that bit 24 is set for this entity is INFERRED (round 28,
     section 2d item 8: the init sets it and registers then). Past both it
     takes the realm it hands to `0x143912190` from bit 0 of `+0x18` (`and edi, 1` at
     `0x14391d4c2`) and, with the third argument 0, calls `0x143912190(this, realm, 1)`
     (`0x14391d551` -> `0x14391d5da..0x14391d5e2`; with an old state other than 0 it first calls
     `0x14391cc20(this, realm)` at `0x14391d541`). That bit is the creation info's flag (section 2b item
     2); that it is 1, the server's realm and the road query manager's, is INFERRED (an entity of the
     other realm would not be updated by the server's simulation tick at all). The same holds for bit
     22 of `+0x18` (section 2 item 7), and for bit 24 and the initial `+0x50` above: if any of them kept the pull from running or the setter from writing on the host, the
     root would keep its construction pose (section 2b item 4) and the road query would never see the
     racer on the road away from its spawn, while the official openings of section 4 follow sightings
     on the road across the map (OBSERVED openings; that they need a moving root is INFERRED).
   - The vehicle component's record has bit 3 of `+8`: the entity's init calls `0x14391a7d0(this, 1)`
     (`0x14416955f`), which builds each component's pass mask from its slots 27 to 31 (`0x14391a730`:
     `+0xd8` is bit 0, `+0xe0` bit 1, `+0xe8` bit 2, `+0xf0` bit 3, `+0xf8` bit 4) and writes it into
     the record's `+8` with mask bit 1 at record bit 3 (`0x14391a8d9..0x14391a907`). For
     ServerRaceVehicleComponent slots 27 and 28 are `0x144c07e50` (true) and 29 to 31
     `0x143f2bc00` (false), so its record carries bits `0x2` and `0x8`. The same slot 28 is the
     `+0xe0` that slot 41 asks before the pull (`0x1441c9e68`); it returns true, so slot 41 never
     calls `0x14391aa00` and the pull runs on every pass-1 update.
   - Order within a pass: registration (`0x1437ae480`) appends `{priority, name hash, manager}` to a
     pending vector at `[list + 0x58]`; the hash is `h = 5381; h = h * 33 ^ byte` over the name
     (`0x1437ae498..0x1437ae4c1`). The pass runner `0x1437b2260` merges the pending entries into the
     active vector `[list + 0x30]` in ascending (priority, hash) order (`0x1437af570`: binary search
     `0x1437af5f1..0x1437af611`; insertion through `0x1437ab9a0`, whose compare at
     `0x1437ab9f5..0x1437ab9ff` is the same), then calls every manager's slot 1 in vector order
     (`0x1437b23c2..0x1437b23e3`) and every manager's slot 2 in vector order on the same thread
     (`0x1437b249d..0x1437b24c6`).
   - Priorities, realms and passes (`qmgr-getters.txt`; names RAN `qmgr.py`, `hashorder.py`): the
     road query manager is priority 1, realm 1, pass 1 (`0x14469ceda..0x14469cefa`), name
     "ServerRaceVehicleRoadDrivingQueryEntity", hash `0xc64ba5cd`. The drift (`0x144733f4a`),
     physics (`0x14469ce3a`), draft (`0x144733eaa`), burnout (`0x144733d6a`) and donut
     (`0x144733e0a`) query managers are priority 1, realm 1, pass 1 too, hashes `0x04cdb211`,
     `0x0d895897`, `0x104cf719`, `0x648acf19` and `0xb3e62978`. The vehicle entity's manager is
     priority 1; its name is "ServerRaceVehicleEntity", hash `0x96256696`: the factory reads the
     name as `[[type]]` with the type from the entity's slot 0 (`0x144168610`: class info
     `0x143023030`), and the static initializer `0x1431a5a70` builds that class info with
     `0x143022f88` as its first field (`0x1431a5a81..0x1431a5a8f` -> `0x1433f4d40` -> `0x1433c6170`,
     `mov [rcx], rdx` at `0x1433c6177`), whose first qword is the string `0x14218bfc8`.
   - So pass 1 runs the drift, physics, draft and burnout queries, then the vehicle entity's update
     (the pull of this tick's chassis pose), then the donut and road driving queries.

5. **What the four reads give for the road query's pose (INFERRED where marked).** In a server tick:
   the samples received since the last tick are unpacked (the keyframed chassis gets the velocity
   that reaches each sample in 1/30 s); the physics step moves the chassis (INFERRED: to the
   sample, and in one step only if the server's physics step is 1/30 s long, not read); in pass 1
   the drift, physics, draft and burnout queries read the root pulled in the previous tick, the
   vehicle entity pulls the chassis's pose (written to the root only while bit 22 of the entity's
   `+0x18` is clear, INFERRED, section 2 item 7; run only with bit 24 set, the initial `+0x50` other
   than 1 and the component in `[entity + 0x1b0]`, INFERRED, item 4), and the road driving and donut
   queries read it. TRACED: that schedule, a zero-lag schedule for the road read. INFERRED: that the
   road query therefore reads the pose of the samples applied in its own tick (explanation A of
   section 5); it rests on the unread hknp step and the conditions just named. The drift queries'
   one-tick lag that official drift chains reproduce (`Players::keyframed_pose_at`, read by
   `scoring::walk_drifting`, `crates/server/src/net/players/scoring.rs:476`; dt023 and dc029) is the
   same mechanism read before the pull. On a tick with no new sample the road query
   reads wherever the step left the chassis: on the last sample if the step keeps no velocity, one
   step past it if it does (iv, NOT read in round 27; round 28, section 2d item 5: the solver's last
   sub-integration damps each motion's velocity by its properties entry, zero damping for id 2, with
   no motion-type test; whether a keyframed motion is integrated there and what its solver entries
   hold were not read).

## 2d. Round 28: the registration state, the step length, the vector fill and the solver's last integration

Listings, scripts and scan outputs: `cache/scratch/post-prologue/lane-owalk/r28/` (`d.sh`, `q.sh`
radare2 on the flat image; `relxref.py`, `fstart.py`, `scan8000.py`, `scan1b0.py`, `scanmp.py`
and `walkrate.py` with `uv run --offline`). TRACED unless labelled.

1. **The initial update state `+0x50` is 0, so the old-state return of section 2c item 4 does not
   fire for the constructor's call (TRACED for the constructors read).**
   - ServerRaceVehicleEntity's constructor `0x144167710` runs its bases through `0x144166bf0` ->
     `0x144166ca0` -> `0x143a07800` -> `0x143a073d0` -> `0x143976780` -> `0x14390fb20`,
     GameComponentEntity's constructor, which stores `dword [this + 0x50] = 0` at `0x14390fb63`
     (`f-14390fb20.txt`).
   - No store to the entity's `+0x50` is in `0x143976780`, `0x143a073d0`, `0x143a07800`,
     `0x144166ca0`, `0x144166bf0` or `0x144167710` up to its call of `0x14391d490` at
     `0x1441678ec` (listings `f-*.txt`); not read: the callees `0x143a8c460`, `0x143a74e00`,
     `0x143a75320`, `0x143948770`, `0x14411b7e0`, `0x14411c7a0`, `0x144166190` and the list part of
     `0x1437a8280` past `0x1437a8345` (that none of them writes `[entity + 0x50]` is INFERRED).
   - So `0x14391d490(this, 1, 0)` compares 0 with 1 and goes on to the bit-24 gate.
2. **Bits 0, 22 and 24 of `+0x18` start from the creation info (bit 24 is also set at init, item 8) and are not set by the
   constructors read (TRACED sources; the values INFERRED).**
   - GameComponentEntity's constructor passes `info + 0x10` to `0x14379dd50` (`0x14390fb35`), which
     hands it unchanged to `0x1437ac140` and the Entity constructor `0x14379df60`; that copies the
     dword at `+0x10` of what it receives, so `+0x20` of the info the creator `0x1441681c0` passes
     (`0x1441681f8..0x144168205`), into `[this + 0x18]`, with `0x2000` from byte `+0x9c` and bit 9
     from the dword `+0x18` (`0x14379df78..0x14379dfd3`).
   - Later in the chain `0x1437ac140` ORs bit 20 (`0x1437ac17c`) and `0x1437a8280(this + 0x40, this,
     1)` sets bit 4 (`0x1437a82b6..0x1437a82b9`); neither touches bits 0, 22 or 24.
   - The creator `0x1441681c0` is held only by the pointer `0x14218d6a0` (RAN `relxref.py`,
     `xref-creator.txt`): slot 8 (`+0x40`) of the factory vtable `0x14218d660`, which the static
     initializer `0x1431a5cb0` installs in the factory object `0x142c430e0`
     (`0x1431a5cdd..0x1431a5ceb`) after `0x14379dff0` registers it in the list `0x142b4c980[1]`
     (`0x1431a5cd8`, `0x14379e017..0x14379e043`; its slot 14, `+0x70`, is the allocator
     `0x1437a4ee0`). Who calls slot 8 and fills the info's flag dword, and with what for this
     entity, was NOT read (the registry's readers `0x14379fe90`, `0x1437a2dd0` were listed, not
     followed): bits 0 (realm) and 22 (setter guard) stay INFERRED; bit 24 (registration) is set at init (item 8).
   - Bit 22's two unidentified setters of section 2b item 2 are called only from `0x1438cea30`
     (`0x1438cea64`, `0x1438cea7a`) and `0x1438d2170` (`0x1438d21d1`) for `0x1438421f0`, and from
     `0x1438d0ce0` (`0x1438d0dd8`) for `0x143843d00` (RAN `relxref.py`, `xref-bit22-unid.txt`); their
     classes were not identified (no string in their first 200 instructions); that they are client
     code, like their neighbours, is INFERRED.
   - Support for the realm, not a read of the bit: the factory registers with index 1
     (`edx = 0xc346a20f + 0x3cb95df2`, 1 in 32 bits, `0x1431a5cc5..0x1431a5cd2`; stored at the
     factory's `+0x24` and used as the list index, `0x14379dffb`, `0x14379e017..0x14379e021`); the
     server's start-up `0x143978d40` walks list 1 (`0x143978d51..0x143978d5c` through
     `0x1437a2dd0`) and calls each factory's slot 4, while the client's `0x1437f9260` walks list 0
     (`0x1437f9271..0x1437f9273`). So the vehicle entity's factory is a server-list factory; that the
     entities it creates carry realm bit 1 is INFERRED.
3. **The `+0x1b0` component vector is filled through the entity's factory (TRACED chain; the
   component's record lacks `0x8000` from construction, TRACED; the fill's time and that the
   component's record is a top-level record of the block, which the fill needs, INFERRED).**
   - The fill `0x143a11b00` is called by ServerRaceVehicleEntity's slot 54 `0x144168f20`
     (`0x144168f46`; slot at `0x14218d218`) and directly from `0x14399a667` and `0x143a11ab8` (RAN
     `relxref.py`, `xref-fill.txt`). Slot 54 is reached through `0x1439a5560` (`mov rax, [rdx]; mov
     rcx, rdx; mov rdx, r8; jmp [rax + 0x1b0]`), slot 13 (`+0x68`, `0x14218d6c8`) of the same
     factory vtable as the creator. The factory's slot 14, the allocator `0x1437a4ee0`, calls slot 8
     (the creator, `0x1437a4fc8`), then `0x1437a5100` for each entry of the entity data's list
     `[data + 0x60]` (`0x1437a502d..0x1437a506c`), then slot 13 (`0x1437a507a`), so the fill runs
     after that loop (TRACED order; that the loop creates the vehicle component is INFERRED:
     the component's constructor `0x1441c7730` is called only from `0x1441c8440` (`0x1441c84be`),
     which is held only at `0x142198e90` (RAN `relxref.py`, `xref-srvc-ctor.txt`,
     `xref-srvc-creator.txt`); `0x1437a5100`'s virtual call through `+0x38` (`0x1437a51f9`) is
     used only as a bool that adds to a byte counter (`test al, al; je 0x1437a5227`,
     `0x1437a5200..0x1437a5222`), so it is not the creation path; the per-entry creation path is
     more likely `0x1437a5350`, called at `0x1437a51cf`, whose result is null-tested
     (`0x1437a51d4`) and which dispatches through `[rax + 0x28]` and `[rax + 8]` (the round-28
     review's read; INFERRED); that it reaches `0x1441c8440` was not read). The allocator is reached through `0x1437a4110` (`0x1437a4164`), a
     virtual slot of many classes (RAN `relxref.py`, `xref-1437a4110.txt`); who builds the info it
     passes was not read. Of the 82 `call [reg +
     0x1b0]` and 2 `jmp [reg + 0x1b0]` sites (RAN `scan1b0.py`, a heuristic), the one read in the
     entity core, `0x1439e1930`, uses a returned flag and is not that call.
   - Flag `0x8000` of a component record's `+8`: the vehicle component's constructor `0x1441c7730`
     runs `0x1441c7000` -> `0x143976670` -> `0x14390fab0`, the GameComponent constructor, which
     clears `0x8000` in the component's own record (`and dword [T + 32 * index + 0x18], 0xffff7fff`
     at `0x14390fadf`, the record at `T + 0x10 + 32 * index`) and sets bit 8 of the record's `+4`
     (`0x14390faf3`). A heuristic byte scan (RAN `scan8000.py`) finds one `or dword [reg + 8],
     0x8000`, at `0x143ecb1ff` in `0x143ecb180` (called from `0x143ecaf8a` and `0x143ecb01a`), which
     turns data booleans at `+0x5c..+0x62` of its second argument into flags of its first; that this
     is not a component record is INFERRED. So the record lacks `0x8000` from construction (TRACED)
     and the component is collected into `[entity + 0x1b0]` when the fill runs after its
     construction (the fill runs after the allocator's component loop, above; that the loop
     constructs the vehicle component, that nothing sets `0x8000` later and that the component's
     record is a top-level record of the block are INFERRED).
4. **The server's step length (TRACED getter; the section clock's 1/30 s grid OBSERVED; the step
   value INFERRED).**
   - The tick loop `0x143975420` (called at `0x143973f13`) has two branches. With its `dl` argument
     set it calls the server tick `0x143973570` once with the frame's delta as the update's float
     `+0x10` (`0x143975445`, `0x1439754c2`, `0x143975501`). With `dl` clear it calls it `edi` times
     (the loop `0x14397556f..0x1439755f0`, the update's `+0x28` the count and `+0x2c` the index) with
     `+0x10` = the timer's fixed step from `0x143929bf0` (`0x143975545`, `0x1439755b2`).
   - `0x143929bf0` returns float `[timer + 0x14]` when byte `[timer + 0x28]` is set and otherwise
     `1.0 / dword [timer + 4]` (`0x143929bf0..0x143929c14`). Which branch the host takes and the
     value of `[timer + 4]` were NOT read.
   - OBSERVED over the MRO capture (32,784 host rows with a walk, rows 1019 to 171698 of
     `lane-police/round16/mro-transport-clocks.tsv`; RAN `walkrate.py`, `walkrate.txt`): the host's
     section seconds sit on a 1/30 s grid (residual walk - 30 * seconds of -0.01 to 0.014, five
     values), and the section clock runs at wall rate (29.9996 grid steps per capture second). The
     TSV's `section_walk` column is computed from the section seconds
     (`extract-transport-clocks.py:22`, `walk = round(value * 30)`), so "30.0 walks per section
     second" holds by construction and is not an observation. That one walk is one simulation tick
     of 1/30 s, the time the keyframe setter aims at, is INFERRED from the grid and from the road
     query's own `dt = interval * f32(1/30)` (`0x14469fc1c..0x14469fc23`).
5. **The solver's last sub-integration writes each motion's velocity with its properties' damping
   and no motion-type test (TRACED; the keyframed case still partly INFERRED).**
   - `0x144f4c970` (under "TtSubIntegrateLast", called at `0x144f614b1`) takes the motions as its
     fifth argument (`[ctx + 0x58]`, `r10 = [rbp + 0x1380]` at `0x144f4c994`) and the motion
     properties as its seventh (`[ctx + 0xa8]`, `r14 = [rbp + 0x1390]` loaded at `0x144f4cb20`;
     `0x144f4c9c6` is `mov r13, [rbp + 0x13a0]`). For each batch of four 32-byte solver velocities
     it takes the motion index from dword `+0x18` of the matching entry of the second array (the
     third argument), read at `[r8 + r12 - 0x38]` with `r8` = arg3 - arg2 (`0x144f4c9fd`) and `r12`
     = arg2 + 0x50, not from the solver velocity's own entry (`0x144f4cb1b..0x144f4cb4f`; corrected
     from the round-28 review's read), the 128-byte motion at `r10 + 128 * index` and the 64-byte
     properties entry by the motion's word `+0x36` (`0x144f4cb53..0x144f4cbd9`), the word
     `0x144a6a760` sets to 2 for the chassis (section 2c item 3).
   - Linear velocity: the solver velocity's first 16 bytes less the matching entry of the second
     array (`r8`, read at `0x144f4cee9..0x144f4cf29`; `0x144f4cf30..0x144f4cfb3`), times `1 -
     [properties + 0x18] * [info + 0x30]` (`0x144f4cfc7..0x144f4d098`; the info is
     `[[arg8 + 0x28] + 0x30]`, `r14` reloaded from `[r15 + 0x28]` at `0x144f4cbdd`); angular the same with
     `+0x1c` (`0x144f4cd81..0x144f4ceb9`). The `1` is the vector at `0x142ca30a0` (loaded at
     `0x144f4cd87`), which reads as zero in the flat image but is written (1.0, 1.0, 1.0, 1.0) from
     `0x141f25640` by the static initializer `0x14323d170` (`0x14323d1ad`, `0x14323d1cd`). After NaN guards and a clip (`minps` against a bound,
     `0x144f4d127..0x144f4db3e`, not read instruction by instruction) the result is stored to the
     motion's `+0x40` (`0x144f4e31b..0x144f4e34d`, `r10 = [rbp + 0x240]` = motions `+ 0x40`) and
     positions to its `+0x00` (`0x144f4e7c8..0x144f4e7f5`).
   - The batch code has no branch from `0x144f4cb1b` to the stores (the first branch after the
     prologue is at `0x144f4e8c7`), so no motion-type test decides whether a motion keeps its
     velocity here; only its properties entry and its solver entries do.
   - The properties constructor `0x144aaebd0(this, preset, ...)` zeroes `+4..+0x3f` and switches on
     the preset (`0x144aaebfe..0x144aaec14`): preset 2 stores 100.0 at `+0x14` and a zero qword at
     `+0x18` (both damping fields), then 0 at `+8` (`0x144aaec5a..0x144aaec74`, `0x144aaeca5`);
     preset 1 the same damping with 1.0 at `+8`; preset 3 30.0 at `+0x18` and `+0x1c`; preset 4 0.01
     and 0.5. `0x144a73850` builds presets 0 to 4 in order and adds each through `0x144a73980`
     (loop `0x144a738ed..0x144a73942`); that table entry 2 is preset 2 is INFERRED (the add's order
     and an empty table at the start were not read). Field names (gravity factor at `+8`, damping
     at `+0x18`/`+0x1c`) are INFERRED from these uses.
   - Where the keyframe velocity goes: the velocity setter `0x144a69300`, which the keyframe setter
     `0x144a69b60` ends in (section 2c item 3), returns at once unless the body record's flags
     (`[record + 0x58]`) have `0x2` (`0x144a6932b..0x144a69333`); when the new linear or angular
     velocity differs from the motion's (`0x144a69339..0x144a69402`) it calls `0x144a617b0` for a
     body whose flags have neither `0x1` nor `0x8` (`0x144a69408..0x144a69411`; INFERRED: activates
     it), writes the linear velocity to the motion's `+0x40` (`0x144a6941f`) and the angular one,
     turned by the motion's `+0x10` orientation, to `+0x50` (`0x144a69423..0x144a6948a`), then calls
     `0x144a6bd60` and `0x144a68250` (not read). The `+0x40` it writes is the field the last
     sub-integration overwrites. Lead, not read: `0x144f4b8d0` indexes a 32-byte array by the
     motion's dword `+0x2c` (`0x144f4b951`, `0x144f4b964`, `0x144f4ba11`; INFERRED: the motion's
     solver-velocity slot), and the two writers found by a heuristic scan set it to `0x7fffffff`
     (`0x144a60f39`, `0x144a964cf`; RAN `find2c.py`); where a valid slot is assigned to a keyframed
     motion was not found.
   - The chassis record carries `0x2`: the body creation `0x143aedd40`, for MotionType Dynamic
     (`esi` 3, `0x143aede8b..0x143aedeb2`), puts the motion id it gets from `0x143aed850` into the
     creation record's `+0xc` (`[rbp + 0x3c]`, record at `[rbp + 0x30]`) and calls the body creator
     `0x144a5f0a0` (`0x143aedfc7`); that, for a record whose `+0xc` is not 0
     (`0x144a5f142..0x144a5f14e`), calls `0x144a72260` (`0x144a5f165`), which ORs `0x2` into the
     body's flags (`0x144a722b3`), and then attaches the motion (`0x144a627b0`, `0x144a5f179`);
     motion id 0 takes the static path `0x144a720c0` / `0x144a6dff0` instead. The keyframe switch
     only ORs `0x4` (`0x144a6a7ea`). Of the other stores to a `+0x58` dword in `0x144a50000..0x144ac0000`
     (`flag58-writes.txt`, a listing grep), `and ~0x6` at `0x144a6acbb` in `0x144a6aaa0` is on its
     path to motion 0 (static); the rest (among them the clear `and ~0xf` at `0x144a7186c` and the
     whole-dword stores at `0x144a6c1c4`, `0x144a6dbe2`, `0x144a71738`, `0x144a717d0`, `0x144a71e65`)
     were not read, and some may be other records' `+0x58`. INFERRED: that `0x143aed850` returns a
     motion id other than 0 (not read) and that none of the unread stores clears the chassis's `0x2`
     after creation.
   - So, INFERRED (it rests on table entry 2 being preset 2, INFERRED above), a motion with
     properties id 2 loses nothing to damping in this step. The round-28 review confirmed that
     preset 2 stores 0 at `+0x18`/`+0x1c` (`0x144aaec5a..0x144aaec74`) and that the constructor's
     tail calls `0x144aaed10` (`+0x20`/`+0x24`) and `0x144aaedf0` -> `0x144aaeef0`
     (`+0x28..+0x3c`) do not overwrite them. NOT read: whether a
     keyframed motion is in these solver-velocity batches at all, what its two solver entries hold
     (the solver set-up before "TtPreSolve" `0x144a65490`), the clip's bound, and the earlier
     sub-steps `0x144f4bc70`. Whether the keyframe velocity persists on a step with no new sample
     therefore stays INFERRED, narrowed to those reads.
6. **What this settles.** Of the conditions section 2c item 5 names, the initial `+0x50` is read
   (0) and the interval is read (0, section 2c item 4, for a new map entry); the section clock's
   1/30 s grid is OBSERVED (the walk column is derived from it), the step length and its tie to the
   simulation tick INFERRED; the vehicle component's record lacks `0x8000` from construction
   (item 3); bit 24 is set at init (item 8); bits 0 and 22, the fill's time against the component's
   construction and whether its record is a top-level record of the block (so the component's
   membership of `[entity + 0x1b0]`), the keyframe switch's gate
   and the hknp step's treatment of a keyframed motion stay INFERRED; the velocity setter's gate (the chassis record's flag `0x2`, item 5) is
   TRACED to the body creation; that the created motion id is not 0 and that no later store clears the flag are INFERRED. The road read is not settled, so no server change was built (the 'Not
   built' change keeps its conditions).
7. **The pass-2 walk and the other callers of the pull walk (round-27 carried items).**
   - Pass 2 does not pull (as far as read). The entity's pass-2 slot 43 `0x143a14fc0` calls `0x14397e1f0` for each
     component of `[entity + 0x1b0]` (`0x143a14fd8..0x143a15024`, call at `0x143a15015`), which takes
     the component's own record and jumps to `0x14397be40` (`0x14397e1f0..0x14397e203`); a second
     loop over `[entity + 0x190]` calls it too, on a record found by index (`0x143a15026..0x143a1508b`,
     call at `0x143a1507f`). That marks the record `0x2000` and calls the component's slot 42
     (`+0x150`) only when the record's `+8` has `0x400` (`0x14397be57..0x14397be6d`), then walks the
     children (`0x14397bebb..`). The mask write of section 2c item 4 maps mask bit 0 to record
     `0x2`, bit 1 to `0x8`, bit 2 to `0x400`, bit 3 to `0x20` and bit 4 to `0x80`
     (`0x14391a8d9..0x14391a907`), so `0x400` comes from slot 29 (`+0xe8`), which is false for
     ServerRaceVehicleComponent, and its slot 42 is `ret 0` anyway (`0x142198658` =
     `0x143293240`). The children walk of `0x14397be40` recurses (`0x14397bf3a`) or calls
     `0x143913040` (`0x14397bf6b`, not followed), neither through slot 41 in the parts read; so pass
     2 does not pull as far as read.
   - The other callers of `0x14397e210`: `0x143a15433` is in `0x143a153b0`, reached only from
     `0x143a15490`, which is ServerRaceVehicleEntity's slot 80 (pointer `0x14218d2e8`; also in six
     other vtables); it finds a component record by index and runs the pull walk on it
     (`0x143a15403..0x143a15433`), so a pull may also happen whenever slot 80 is called, which was
     NOT found. `0x1439ac3fa` and `0x1439ac54d` are in `0x1439ac240` and `0x1439ac470`, held by the
     vtables at `0x142036830` and `0x1420371f0`/`0x142037420`/`0x1420376e8`, not
     ServerRaceVehicleEntity's; `0x1436f5145` is in `0x1436f5050` (held at `0x141fbb848`); and
     `0x1445f0dbb`'s function `0x1445f0ce0` has no direct reference found (RAN `relxref.py`,
     `xref-pullcallers.txt`). INFERRED: an extra pull through slot 80 before pass 1 would not
     change what the road query reads, since the pass-1 pull runs after the physics step and before
     it; one between the pass-1 pull and the road query would.
8. **Bit 24 is set at the entity's init, which registers the entity for its passes (TRACED).**
   - ServerRaceVehicleEntity's slot 48 (init, `0x144169540`, pointer `0x14218d1e8`) calls
     `0x143a14810` first (`0x14416954d`), which calls `0x14397dd10` first (`0x143a1482b`), which ORs
     bit 28 into `+0x18` (`0x14397dd1a`) and calls `0x143919220` (`0x14397dd24`), GameComponentEntity's
     own slot 48 (pointer `0x14201ac38`). `0x143919220` ORs bit 24 into `+0x18` (`0x143919225`),
     runs `0x1437a8280(this + 0x40, this, 1)` (`0x143919254..0x14391925e`) and, when the update
     state `[this + 0x50]` is not 0, tail-jumps to `0x143912190(this, bit 0 of +0x18, state)`
     (`0x143919263..0x14391927a`). Not named before and not read: between those, it tests
     `+0x18 & 0x60000` and calls `0x143ccd440` (`0x143919232..0x14391924f`).
   - So the constructor's `0x14391d490(this, 1, 0)` stores state 1 (item 1) and registers at once
     only if the creation info already set bit 24; otherwise the init registers with that state 1,
     which slot 6 turns into interval 0 (section 2c item 4). Slot 6 `0x143755330` reaches that
     interval-0 store only for a new map entry: for an entity already registered, `jne 0x143755656`
     at `0x1437553a4` takes a path that was not read. So if the creation info set bit 24, the
     constructor registers and the init's second `0x143912190` takes that unread path, and its
     interval is not read. Only for the case without bit 24 in the creation info is the entity
     registered for passes 0, 1 and 2 with interval 0 once its init has run; that the init runs for
     every created entity is INFERRED (the caller of slot 48 was not read). The creator
     `0x1441681c0` also calls `0x144166d60` after the constructor and before the init
     (`0x144168218`); that it leaves `+0x50` and `+0x18` as they are was not read. Bit 24 no longer
     rests on the creation info.
     A heuristic scan for other `or dword [reg + 0x18], 0x1000000` finds only `0x1436f7fd2` in
     `0x1436f7e80`, under a data flag (RAN `scanbit24.py`); none of its byte forms for bit 22 at `+0x18` or
     `+0x20` matches.

## 3. Not traced, and why each still matters

- **When the root is pulled.** The road query reads rows 0, 2 and 3 of slot
  `byte [T + 9] + 2 * byte [T + 0xa]` (in 32-byte units) of `T = [entity + 0x38]`
  (`0x1446a0bc8..0x1446a0c28`). The writer scan (`rootwrite_scan.py`, output `rootwrite_scan.txt`)
  lists seven sites: `0x1436e70f8`, `0x1437a8681`, `0x1437f7906`, `0x1438ff56e`, `0x14390fb7f`,
  `0x143920236` and `0x143aeab6e`. Read: `0x143920236` (in the setter `0x143920200`, item 7),
  `0x14390fb7f` (a store at `0x14390fb79..0x14390fbb5` in GameComponentEntity's constructor
  `0x14390fb20`, section 2b item 4),
  `0x143aeab6e` (in `0x143aeaac0`, reached only from `PhysicsProxyEntity`'s slot 25 `0x143aea350`)
  and, by the round-26 review, `0x1437a8681` (in the component setter `0x1437a8630`, which reads the
  root byte and does not write the root slot). Not read in round 26: `0x1436e70f8`, `0x1437f7906`
  and `0x1438ff56e`; round 26b read them (section 2b item 4), and none writes this vehicle's root.
  Who calls the vehicle entity's slot 26 was not found in round 26; round 26b found it: the
  vehicle component's slots 25 and 41 through the helper `0x1437a73b0` (section 2b item 8). If it runs
  every tick after the physics step and the chassis body moves in that step, the transform advances
  between samples; if it runs only when a sample sets the bodies, it is held, and its place against
  pass 1 gives the lag. Round 27 (section 2c item 4): slot 41 runs in pass 1 of every simulation
  tick, from the vehicle entity's update manager, after the physics step and before the road query
  (a schedule; the entity's realm bit, its bits 22 and 24, its initial `+0x50`, the component's
  membership of `[entity + 0x1b0]` and the hknp step INFERRED, as named there).
- **What the body command does.** Taking a car queues body command `0x203` and leaving it `0x302`
  (`0x1441c9d65`, `0x1441c9e1d` through `0x143adaaa0`). The reader is `0x143ad72f0`, the first call of
  the sync loop (`0x143ad6fbe`): the command's low byte sets bit 2 or 3 of the body's pending word
  (`0x143ad73b9..0x143ad7402`); bit 2 (`0x302`) calls body virtual `+0x220` with 1, bit 3 (`0x203`)
  with 0 (`0x143ad778c..0x143ad7814`). What `+0x220` and the loop's skip test `+0x200` mean was not
  read in round 26: the body class was not identified. Round 26b read both for class RigidBody
  (section 2b item 5): `+0x220` marks the body and wakes its island only for a body with flag `0x2`,
  and `+0x200` lets the sync loop process only bodies with flag `0x8` and without `0x1`. In every player-car
  blueprint read (57 of 57), the host's chassis is a Dynamic RigidBody (section 2b item 6).
- **Where the sync sits.** `0x143af10e0`, which the simulation tick calls at `0x14391ddcb` between
  pass 0 and pass 1, calls virtual `+0x10` on each element of the list at `[[sim + 0x68] + 8]`
  (`0x143af1107..0x143af1128`); `0x143adc230`, slot 2 of vtable `0x14208afa0`, holds both calls of the
  sync loop (`0x143adc7b1`, `0x143adc977`). That the list's elements carry that vtable is INFERRED
  (not read at run time). With slot 0 a no-op for this class it no longer decides the walk.

## 4. The fifteen ordinary openings: O - F (OBSERVED bounds; RAN `of_table.py`)

F is the walk of the host frame that first carries the racer's plb, P the walk of the frame that
first carries the pursuit's PursuitInfo, and the opening walk O lies in (previous frame, P]. Walks are
the frames' section walks (`lane-police/round16/*-transport-clocks.tsv`; Manu extracted the same way,
`manu_clock.py`); openings from `lane-open2/trace/delays.txt`.

| Recording | Sighting (s) | plb | F | P | O - F |
| --- | --- | --- | --- | --- | --- |
| outlaw drag | 789.095 | 2089 | 368604 | 368613 | 7..9 |
| Manu | 977.678 | 4918 | 454709 | 454724 | 13..15 |
| E1026 | 175.580 | 983 | 38814 | no PursuitInfo while the plb lives | - |
| outlaw drag | 823.272 | 2373 | 369630 | 369639 | 7..9 |
| Manu | 315.980 | 1893 | 434858 | 434867 | 7..9 |
| MRO | 535.520 | 2512 | 378947 | 378953 | 4..6 |
| MRO | 2977.553 | 7103 | 452207 | 452213 | 4..6 |
| Manu | 229.650 | 1219 | 432269 | 432275 | 4..6 |
| Manu | 771.944 | 3732 | 448538 | 448544 | 4..6 |
| Manu | 266.941 | 1453 | 433388 | 433394 | 4..6 |
| Manu | 1144.942 | 5808 | 459728 | 459734 | 4..6 |
| E1026 | 580.044 | 3057 | 50949 | 50955 | 4..6 |
| MRO | 3019.124 | 7309 | 453455 | 453461 | 4..6 |
| MRO | 2940.820 | 6891 | 451106 | no PursuitInfo while the plb lives | - |
| MRO | 578.826 | 2921 | 380249 | 380261 | 10..12 |

- Counted from `of_table.tsv` (its rows marked 'not ordinary (excluded)' left out): eight ordinary
  openings give 4..6, three 7..9, one 10..12 and one 13..15, and two have no PursuitInfo while the
  plb lives; 8 + 3 + 1 + 1 + 2 = 15.
- The round-19 plan's test needs O exactly: creation-walk-first gives O - F in 5..7, next-walk-first
  6..8. Of the fifteen bounds, 11 admit both hypotheses (the eight 4..6 contain 5 and 6, the three
  7..9 contain 7), 2 admit neither (MRO 578.826 s, plb 2921, 10..12; Manu 977.678 s, plb 4918,
  13..15) and 2 have no PursuitInfo. The table does not decide between the two hypotheses, and it
  does not yet hold the plan's condition (only openings where the racer was on the road and
  speeding steadily before the sighting): the opening offence of each was not checked.
- **Open difference.** The two openings MRO 578.826 s and Manu 977.678 s contradict the model of a
  query started on zeros that opens after eight updates from its creation, under both hypotheses:
  their pursuits opened at least two and at least five walks later than either allows. Whether they
  are openings by another offence, a pursuit of another racer, or a query not started at the plb's
  creation was not read.
- **Participants not settled.** `of_table.py` prints the ChaseTargetGoal target of each PursuitInfo
  but does not check it. Of the 15 ordinary rows, 13 have a PursuitInfo, and in 5 of those 13 its
  target is None (Manu 977.678, MRO 535.520, MRO 2977.553, Manu 229.650, E1026 580.044; recounted
  from `of_table.tsv`, `lane-owalk/r27/recount-target-none.txt`), so nothing there shows that P is
  this racer's pursuit; P is the first PursuitInfo frame after the plb, not a pursuit proven to be
  the racer's. The two rows without a PursuitInfo (E1026 175.580, MRO 2940.820) have no target at
  all; an absent field is not a None value.
- O exactly needs the age of the mode's first record, as section 11.65 item 6 used for MRO ep3
  (0.101292 s on walk 436739). The timelines used here do not carry it; the decoder that gave that
  value was not identified in this round.
- INFERRED, only if every ordinary opening is a steady Speeding opening on a query started on zeros:
  in the eight 4..6 openings next-walk-first allows only O - F = 6, so O on a frame walk and the plb on
  the first walk of its frame window in all eight, and creation-walk-first allows only 5 or 6. Both are
  unlikely by chance for a sighting arriving at a random phase, which would point at openings that do
  not wait eight updates from the creation. Not used for anything until the offences are checked.

## 5. What this means for won-outlaw-02-stage

- Through the server's real path a constructed sighting on walk 436728 or 436729 opens on 436738,
  not 436736 (round-19 plan section 2.3, INFERRED there and not rerun here); the recorded sighting
  alone opens on 436739.
- The official walk 436736 needs the root transform inside 10 m at pass 1 of walk 436729. The
  remaining explanations are: A (no read lag and sequence 1016 received on walk 436729), C (the query
  not started on zeros), D (the lane distance of revision 436700) and B through the pull of section 2 item 7 (traced as
  far as the body; its schedule and the body's motion are not). This round excludes only the listener
  part of B.
- Round 26b (section 2b items 5, 6 and 8): the keyframed route carries the body on between samples
  by the set's own velocity. The host's chassis is created Dynamic but its vehicle component
  switches it to Keyframed at init when its userData nibble is `0x10` (not read in round 26b; `0x10`
  in round 27, section 2c item 2); if so, the
  keyframed route applies on the host (item 8). Read before item 8: the host's chassis in the
  57 player-car blueprints read is Dynamic, placed at each sample at once. So, if the userData
  nibble is not `0x10`, B is possible only through the host's own physics step moving the dynamic
  chassis between samples, whose velocity source was not read; if it is `0x10`, the keyframed route
  of item 8 is a second route. Revision 436700 moved one walk by its own velocity is about 9.90 to 9.96 m from the lane
  (round-19 plan section 3, CONSTRUCTED); that the host's step gives the chassis that velocity is
  not shown by anything read. No rule can be built from this yet.
- Round 27 (section 2c): the nibble is `0x10`, the chassis is keyframed after init, the unpack runs
  before the physics step, and the pull runs after that step and before the road query in pass 1:
  the zero-lag schedule is TRACED. That the road query reads the samples applied in its own tick
  (explanation A) is INFERRED: it rests on the unread hknp step (that the step carries the keyframed
  chassis to the sample, and the server's step length against the 1/30 s the keyframe velocity is
  aimed at) and on the conditions of section 2c items 3 and 4 (the entity's realm bit, its bits 22
  and 24, its initial `+0x50`, the keyframe switch's gate and the component's membership of
  `[entity + 0x1b0]`, all INFERRED). Through the real path with a constructed sighting on walk 436728 or 436729, the road
  query would first read revision 436702 on the walk whose receive step first holds it: 436729 or
  436730 (the capture cannot say, section 11.65 item 5), opening on 436736 or 436737 (the tracker
  test's own counts, `mro_ep3_a_sighting_before_the_recorded_one_opens_on_the_official_walk`). If a
  keyframed motion keeps its velocity on a step with no new sample (NOT read), the chassis read on
  walk 436729 without revision 436702 has moved on from revision 436700 by one or two steps of the
  keyframe velocity (436700 applied on walk 436727 or 436728; acknowledged in the frame of 436727).
  One step of 436700's own velocity puts it about 9.90 to 9.96 m from the lane (round-19 plan
  section 3, CONSTRUCTED), inside 10 m; two steps were not computed, and that the keyframe velocity
  equals the revision's own was not shown. Under those conditions, and only for the one-step case,
  the opening is 436736 (CONSTRUCTED); the two-step case was not computed.
- None of that moves the case. The recorded sighting is delivered on walk 436732, the query starts
  there, and every input from 436732 on is on the road above 70 mph, so it opens on 436739
  (`crates/server/src/pursuit/tracker/tests.rs`, the last assertion of
  `mro_ep3_a_sighting_before_the_recorded_one_opens_on_the_official_walk`, RAN in round 27,
  `lane-owalk/r27/test-mro-ep3.log`). That test passes one fixed input set (`MRO_EP3_WALKS`); 'under
  any pose rule' is INFERRED from it: that no pose rule can open the query sooner when every walk
  from its creation is on the road above 70 mph. What separates 436739 from 436733..436736 is the walk of the
  sighting call no recording holds (section 11.65 items 1 and 2), not the pose rule.
- Decided 10 December 2026 (option (b) of `cache/scratch/post-prologue/r29/DECISION.md`;
  `pursuit-opening-solo-official.md`): the case compares the official solo opening, 436738..436739
  (the recorded sighting received on walk 436731 or 436732, plus seven). By walk 436731 the host
  holds revision 436702, received by walk 436730, under our rule and any official one, so the solo
  opening is reached whatever the pose rule, and the zero-lag road read is not needed for this
  case.

## 6. Decision the remaining gap needs (for the owner)

Decided on 10 December 2026, by neither option below: the opening is compared with the official solo
opening 436738..436739 (option (b) of `cache/scratch/post-prologue/r29/DECISION.md`;
`pursuit-opening-solo-official.md`). The case keeps its `["walk_order"]` row alone (test_story_cases.py :779 after the round-30 comment edit), and lines 786-789
are unchanged. The options are kept as they were put.

`tools/conformance/test_story_cases.py` line 777 (research `5d30d5261`, unchanged at the lane's
head) pins won-outlaw-02-stage's INPUT-LIMITED rows to `["walk_order"]`, and lines 784-787 require
every other row of that case to name the road query's constructor `0x144699ab0` in its absent data
(line 786) and a `pursuit::tracker::tests::` test (line 787). Those are expected values; nothing
here changes them. To let the case pass without a traced rule, a decision would have to say one of:

1. An `opening_walk` row for won-outlaw-02-stage may be named INPUT-LIMITED (line 777), with absent
   data naming the sighting call no recording holds (the handler `0x14462c2e0`, Cops selector 4
   method 0; section 11.65 items 1 and 2) instead of `0x144699ab0` (lines 784-787), AND the fixture
   may supply the walk on which the host first read revision 436702 (436729, FITTED). The capture
   bounds when the host received or held revision 436702 to walk 436729 or 436730; a READ on walk
   436729 fits only a read with zero lag (explanation A). Round 27 traced the zero-lag schedule of
   the road query (section 2c items 4 and 5); explanation A itself is INFERRED, resting on the
   unread hknp step and the INFERRED conditions named there (the entity's realm bit, its bits 22 and
   24, its initial `+0x50`, the keyframe switch's gate, the component's membership of
   `[entity + 0x1b0]`). Under the server's one-walk pose lag
   a read on 436729 would need receipt on 436728, which the 75 ms acknowledgement floor excludes.
   The sighting alone gives 436738 under that lag; or
2. the case stays failing, and the Mac chain's step 4 stays blocked by it. Round 27 read the four
   items this option used to wait for (section 2c) except the persistence of a keyframed motion's
   velocity in the hknp step; none of them can move the case, because the recorded input starts
   the query on walk 436732 (section 5). Under this option the case can pass only on an input that
   holds the sighting call, which no recording does.

## Not built

No server or harness change. The fixture of the round-19 plan section 4(b) through the real path was
not written: under today's pose rule it would assert 436738 and fail the recorded interval
436733..436736 it was meant to reproduce.

Round 27, named and not built:
- The road query's read lag. Section 2c gives the road driving query (and the donut query) the
  pose pulled in its own tick (a TRACED schedule; the read of the samples applied in that tick is
  INFERRED, section 2c item 5); the server reads `Players::keyframed_pose_at`, one tick behind, in
  `scoring::walk_road` and `scoring::walk_hooning`. `walk_hooning` serves the burnout query too,
  which reads before the pull, so the change must give the donut sample alone the tick's own pose.
  The change would move every road-query input of the pursuit cases and every donut input one walk
  earlier; it does not move won-outlaw-02-stage (section 5). Since the round-29 decision
  (section 5, last item) this case does not need it either: the official solo opening is reached
  whatever the pose rule. It stays not built, with its conditions (section 2d items 6 and 8), for
  the other road-query and donut inputs, and needs the police story cases and the donut cases run
  on it.
- The drift, physics, draft and burnout queries read before the pull (section 2c item 4), which
  agrees with the one-tick lag `Players::keyframed_pose_at` carries for the drift query
  (`scoring::walk_drifting`, `scoring.rs:476`) and the burnout query (`scoring::walk_hooning`,
  `scoring.rs:536`) today; what the server reads for the physics and draft queries was not checked
  in this proposal.
- The persistence of a keyframed motion's velocity on a step with no new sample (hknp step, not
  read in round 27; narrowed in round 28, section 2d item 5) decides whether the road read on such
  a walk is the last sample or one step past it.
- Round 28 (section 2d items 6 and 8): the reads did not settle the road read (bits 0 and 22, the
  component's membership of `[entity + 0x1b0]`, the keyframe switch's gate and the keyframed
  motion's place in the solver stay INFERRED), so the change above was not built.
- Carried from round 27 (round 28 read them, section 2d item 7: pass 2 does not pull as far as read; slot 80
  `0x143a15490` may pull at a time not found): the other callers of `0x14397e210` (`0x1436f5145`, `0x1439ac3fa`,
  `0x1439ac54d`, `0x143a15433`, `0x1445f0dbb`; of these `0x143a15433` sits in `0x143a153b0`, which
  is reached only by the jump at `0x143a154ae`) and `0x14397be40`, which `0x14397e1f0` reaches
  (`0x14397e203`). Lead: the vehicle entity's pass-2 slot 43, `0x143a14fc0`, calls `0x14397e1f0` at
  `0x143a15015` (also called at `0x143a1507f` and `0x1439ac1d5`), so a component's record may also be
  walked in pass 2. Section 2d item 7 answers part of this: slot 42 is called only for flag `0x400`,
  the vehicle component's slot 29 is false (`0x1421985f0` -> `0x143f2bc00`) and its slot 42 is
  `ret 0` (`0x142198658`). Still open: the children walk through `0x143913040` (`0x14397bf6b`) and
  the caller of slot 80 (`0x143a15490`).
