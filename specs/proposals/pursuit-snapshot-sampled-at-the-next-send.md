# A pursuit's opening snapshot holds the charges made before the host's next send, not before its own late send

Proposed for the owner's review (#409, round 37, lane fold). No spec file is changed. It makes
precise when "the server announces the pursuit" in PUR-FIN-OPEN-001/002 and PUR-ACT-NEW-005
(all DRAFT, `specs/police/opening-fine-total.feature`, `specs/police/fines-between-pursuits.feature`).
Built in server `nfs_world::session` (`Host::replication_sampled`, `pursuit_opening::unpublished`),
test `net::players::pursuits::tests::queue_order::an_unrelated_section_ahead_does_not_fold_the_activation_into_the_creation`.

## Rule

- The pursuit mode's creation record (fine ledger, chase state fields 9/10/12, CopFineTracker heat)
  shows the charges and chase state made before the host's first send after the mode was created.
- A charge made after that send (for example the activation's IgnoredSurrender top-up on the next
  HeatEscalation walk) arrives once, as its own fine call, after the creation, even when our host
  still holds the creation behind an earlier, unrelated ghost section.
- A charge made before that first send is still part of the opening snapshot (PUR-FIN-OPEN-001
  unchanged).

## Evidence

- OBSERVED (official ref-mro, world.json of ref-mro-3f39bf73-56722cea, TT020 ep5): the host row at
  2977.884 s (row 154829) creates the pursuit ghosts *7104, *7108 (the mode), *7110, *7111, *7112
  together with 17 updates of other ghosts (6764, 7102, 233, 676, 677, 7058, ...); the previous host
  row is 2977.788 and the next 2977.983. The official host sends one ghost section per packet,
  about every 100 ms, with every pending ghost in it. The mode's snapshot holds `[[10, 1, 95]]`;
  the top-up `fine 0 +405` and the activation come two packets later at 2978.081 s (+0.197 s,
  rows `(0, 4), (0, 9), (12, 0)`; fixture `pursuit-order-mro-tt020-ep5.json`).
- OBSERVED (ours, round 36 lane traffic, won-time-trial-020-nar-mro-account): server creation
  164.200, a one-record section (ghost 340) queued just ahead, the activation charged at 164.233,
  the creation on the wire only at 164.300 with the 405 in its snapshot. Our session sends one
  queued section per send, so a creation can wait behind unrelated sections the official host
  would have sent in the same packet.
- CONSTRUCTED (round 37 test): same creation (20,250 tick) and activation (20,300 tick) in two
  runs; one unrelated ghost section queued ahead of the creation in run 2. Before the change run 2
  folded the top-up into the snapshot; after it both runs match the official order.

## Not changed

- Our wire cadence: the creation can still leave one send later than the official packet would
  carry it (one section per send, 50 ms). Only the sampled state follows the official packet.
