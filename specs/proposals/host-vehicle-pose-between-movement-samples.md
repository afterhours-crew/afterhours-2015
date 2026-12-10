# What moves a racer's car on the host between two movement samples

Evidence for the open point of the draft file `specs/police/pursuit-offences.feature` "which of the
racer's reported positions and speeds the host holds on each update", and for the research pursuit
specification section 11.65 (items 5 and 7: the opening walk of `won-outlaw-02-stage`, ours 436739,
recorded 436733..436736). No scenario text is proposed and nothing in a `.feature` file was edited.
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
  that pull, and the lag of the read (zero or one walk) is still open.
- Round 26b (section 2b): the root slot's index is written at allocation and no later write of it
  was found by a heuristic scan (INFERRED fixed, item 3), so the lag is a question of schedules only
  as far as that scan goes; all seven root-writer sites are read; client code and two unidentified
  functions were found to set bit 22 (its value for this entity is INFERRED clear, not read); a RigidBody keyframes a keyframed body
  toward a near sample but places any other body at once, and its `+0x168` returns the body's
  transform (TRACED for that class); and in all 57 player-car blueprints read, the host creates only the chassis
  body whose MotionType is Dynamic (READ data, INFERRED realm mapping), so the host places the
  chassis at each sample at once, unless the vehicle component's init switches it to Keyframed,
  which it does when the chassis's userData nibble is `0x10` (TRACED chain, nibble not read; item
  8). The root is pulled by the vehicle component's slots 25 (init) and 41 (item 8). Who calls slot
  41, where the unpack runs against the physics step and the userData nibble are NOT read, so the
  question is still not settled.
- So no change of the server's pose rule (`Players::keyframed_pose_at`,
  `crates/world/src/replication/players/vehicles.rs`, read by `scoring::walk_road`) is grounded by
  this trace, and none was made.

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
   call writes an identity local transform for the vehicle component (`0x1441cace0` -> `0x1437a8530`)
   and does not write the root slot.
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
     `0x4`, sets its velocities from `0x142ca3090`, which reads as zero in the image (`0x144a69300`).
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
   calls the unpack was NOT found in `0x14402c000..0x144040000`, so where the sample is applied
   against the physics step and pass 1 is still not read.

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
     (`0x144169555`); that the vehicle component's record has the bit is INFERRED.
   - `0x1441caa90` (`motionswitch-fn.txt`) copies the chassis's userData (body `+0x2c8`) into the
     body record's `+0x88` (`0x1441caab9..0x1441cab0a`). When that userData's nibble
     (`(dword [+4]) & 0xf0`) is `0x10` and body `+0x228` is not 1, it queues a motion-type command
     through `0x143adb8c0` (`0x1441cab12..0x1441cab9f`): motion 2 when its second argument is set
     (as slot 25 passes), otherwise 3. RigidBody `+0x228` (`0x143ad0ea0`) returns 1 for record flag
     `0x1`, 2 for flag `0x4` and 3 otherwise, which makes `0x4` the keyframed flag (TRACED, replacing
     the Havok reading of item 5). `0x143adb8c0` queues `0x405` for 2 and `0x504` for 3; the reader
     `0x143ad72f0` turns them into pending bits 5 and 4 (`0x143ad73b9..0x143ad7402`) and calls body
     `+0x230` with 2 for bit 5 and with 3 for bit 4 (`0x143ad74bd..0x143ad74eb`,
     `0x143ad7470..0x143ad749e`). RigidBody `+0x230` jumps to `0x143adb3f0`, not read; that it sets
     the motion type is INFERRED from `+0x228`. In the same branch (nibble `0x10`, `+0x228` not 1)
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
   - So, if the chassis's userData nibble is `0x10` (not read), the host's chassis, created Dynamic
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
     against the physics step and pass 1 was NOT found.

**What 2b settles and what it does not.** The slot index is fixed as far as a heuristic scan
finds (INFERRED, item 3), so the lag question is only about schedules under that reading. The root is pulled from the chassis by the vehicle entity's slot 26, which the
vehicle component calls at init (slot 25) and from its slot 41 (item 8). The chassis is created
Dynamic (item 6) and switched to Keyframed at init when its userData nibble is `0x10` (item 8, not
read); if it is, a near sample is reached in the physics step after the unpack and the chassis keeps
moving by that velocity between samples (explanation B, INFERRED persistence). The walk count still
needs: who calls the vehicle component's slot 41 and when (against the physics step `0x143af10e0`
and pass 1 of `0x14391dd40`), where the unpack runs against the physics step (item 7), and the
userData nibble. None is read, so no server rule follows from 2b.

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
  pass 1 gives the lag.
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
  switches it to Keyframed at init when its userData nibble is `0x10` (not read); if so, the
  keyframed route applies on the host (item 8). Read before item 8: the host's chassis in the
  57 player-car blueprints read is Dynamic, placed at each sample at once. So, if the userData
  nibble is not `0x10`, B is possible only through the host's own physics step moving the dynamic
  chassis between samples, whose velocity source was not read; if it is `0x10`, the keyframed route
  of item 8 is a second route. Revision 436700 moved one walk by its own velocity is about 9.90 to 9.96 m from the lane
  (round-19 plan section 3, CONSTRUCTED); that the host's step gives the chassis that velocity is
  not shown by anything read. No rule can be built from this yet.
- So the row cannot meet the method decision through the pose rule as it is grounded today. A server
  change would rest on a rule no address shows.

## 6. Decision the remaining gap needs (for the owner)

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
   436729 fits only a read with zero lag (explanation A). Under the server's one-walk pose lag a
   read on 436729 would need receipt on 436728, which the 75 ms acknowledgement floor excludes. The
   sighting alone gives 436738; or
2. the case stays failing until the schedule of the vehicle component's slot 41 (which pulls the
   root, section 2b item 8), the chassis's userData nibble (which decides the switch to Keyframed),
   the persistence of a keyframed motion's velocity in the step, and the place of the sample unpack
   against the physics step are read, and the Mac chain's
   step 4 stays blocked by it.

## Not built

No server or harness change. The fixture of the round-19 plan section 4(b) through the real path was
not written: under today's pose rule it would assert 436738 and fail the official interval.
