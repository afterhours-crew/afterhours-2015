# Status: DRAFT (not approved)
#
# Sources named in the evidence comments (all in the private research workspace): "the lane" is
# the minimap police marker research of 12 December 2026 (issue #409, r37 minimap lane, its
# client-path, official-wire and synthesis notes, two adversarial reviews and the held-out timing
# record); captures are named by their research names (drag = Outlaw Drag ep4, MRO, e1026, Manu,
# OML = Outlaw Medium Long); times are capture clock seconds. Client addresses are virtual
# addresses in the game client image.
# The minimap draws a pursuing cop only when three things hold together (TRACED in the lane): the
# cop is in the participant location map bound to the location service's slot 1 or 2
# (0x14439cf00; 0x14439c750 writes slot 1 to the service's +0x1d0, the reader being the service's
# +0x30 interface, constructor 0x1443968a0); the cop's group in the first map listing it, in the
# order slot 3, 0, 1, 2, equals the local racer's (0x14439ae50 -> 0x14439ab20 -> 0x14439aa70); and
# the cop is on its pursuit's CopMap (0x144271290). Which slots a map uses is decided by the host.
# "The police map" below is the map the server binds to slot 1. "An update of the police map" is
# a recorded ParticipantLocationMap update of that map, or its creation.

Feature: Police on the minimap
  The server lists the pursuing police in a location map the minimap reads, so that a pursuing
  officer's car shows as a police marker near the racer.

  # Server: crates/world/src/replication/players/locations.rs::Players::sync_police_locations
  # Evidence [TRACED, OBSERVED]: the police test 0x14439cf00 and the group gate 0x14439ae50 (lane
  #   client-path). Official hosts bind all four slots in one row at world join (e1026 maps
  #   618-621, MRO 675-678, drag 2085-2088); 18 of the 19 CopMap entries of the three captures
  #   are in the slot-1 map at the first update after their join (lane synthesis), Manu 29 of 29.
  #   The server at f2c5788b never bound slot 1, and no police marker of any kind was seen in the
  #   Windows playtest of that build (pursuit 771, an officer 4.78 m away).
  @PUR-HUD-MAP-001
  Scenario: A cop the pursuit names is on the police map at the map's next update
    Given a racer whose car is on the human location map
    And no cop is on the police map
    When a cop of the racer's pursuit joins its CopMap
    Then the next update of the police map lists the cop at its car's position
    And that update binds the police map to the location service's slot 1 if it is not bound yet
    And the location service's slots 0, 2 and 3 keep their maps

  # Server: crates/server/src/net/players/rivals.rs::PlayerListener::police_locations
  # Evidence [OBSERVED]: drag cop 2257 is in the slot-1 map continuously from 823.681 to
  #   996.782 s, across its CopMap's empty cooldown 874.284-875.883; every MRO and e1026 cop is
  #   still in slot 1 at the first update more than 2.5 s after leaving its CopMap (second
  #   adversarial review). The minimap still hides it then: the CopMap is empty (0x144271290).
  @PUR-HUD-MAP-002
  Scenario: A cop the cooldown hides stays on the police map
    Given a cop of the racer's pursuit is on the police map
    When the pursuit's cooldown takes the cop off the CopMap
    Then every update of the police map during the cooldown lists the cop

  # Server: crates/world/src/replication/players/locations.rs::Players::sync_police_locations
  # Evidence [OBSERVED, CONSTRUCTED]: OBSERVED - official cops leave the slot-1 map from 0.1 s
  #   before to 40.7 s after their mode's deletion (drag 2257 at 996.782, mode at 996.884; MRO
  #   1694 +2.3 s, 1476 +25.3 s, 1106 +40.7 s; e1026 1228 +19.9 s, 1731 +15.6 s), and slot 1 also
  #   lists cops before any pursuit names them (drag 13 at 785.978, CopMap 789.482): the official
  #   membership rule is broader and not known. CONSTRUCTED - the server lists only the cops the
  #   live pursuit names (its CopMap and the cooldown's hidden cops), a stated subset that is
  #   enough for the minimap, whose CopMap check decides the marker. A participant listed in a
  #   location map cannot be deleted while listed, so a deleted cop leaves in its deletion.
  @PUR-HUD-MAP-003
  Scenario: A cop the pursuit no longer names leaves the police map at the map's next update
    Given a cop of the racer's pursuit is on the police map
    When the pursuit stops naming the cop, because the pursuit ended or the cop was taken off it
    Then the next update of the police map does not list the cop
    And the police map stays bound to the location service's slot 1
    And a cop whose participant is deleted leaves the police map before the deletion, in the same batch

  # Server: crates/world/src/replication/players/locations.rs::Players::sync_police_locations
  # Evidence [TRACED, OBSERVED]: the group gate hides a cop whose group differs from the
  #   racer's, and the first map listing a participant gives its group (lane client-path). The
  #   cop's group equals the racer's in 643 of 643 official slot-1 samples, group 6 in the later
  #   MRO modes included (lane synthesis).
  @PUR-HUD-MAP-004
  Scenario: A cop on the police map carries the racer's group and is on no other location map
    Given the racer is listed on the human location map under its group
    When an update of the police map lists a cop
    Then the cop is listed under the racer's group
    And neither the human location map nor the rival location map lists the cop

  # Server: crates/world/src/replication/players/locations.rs::POLICE_MAP_PERIOD_MS
  # Evidence [OBSERVED, CONSTRUCTED]: OBSERVED - median gap between official slot-1 map updates
  #   2.100 s (MRO 676, e1026 619, Manu 630) and 2.200 s (drag 2086), OML 4.200 s; a cop joining a
  #   CopMap appears in the slot-1 map from the same update to about 3.1 s later (Manu 29 of 29 at
  #   +0.25 s; OML 1 of 5 at +0.25 s, the others at +1.999, +2.099, +2.100 and +3.100 s; held-out
  #   timing record). CONSTRUCTED - the server's map publishes on ticks 2.1 s apart counted from
  #   the session's first location sync, membership changes included.
  @PUR-HUD-MAP-005
  Scenario: The police map publishes on its own period of 2.1 seconds
    Given the session's location sync started at time T
    When a cop joins the CopMap between two of the police map's ticks
    Then the cop is first listed by the first update at or after the next tick T + k x 2.1 s
    And no update of the police map is sent between two ticks

# Open, not specified here:
#   - the official rule for cops listed outside any CopMap, and slot 2's meaning (drag 2257 was in
#     slot 2 from 808.28 to 820.881 s, before its pursuit; e1026's slot-2 map holds low ids 9-29);
#   - whether the GameMode's deletion clears the client's DisplayCopsOnMap list, and so whether
#     the official late removal is ever visible;
#   - a cop without a car: the installed provider hides it (provider+0x394, 0x14439af6c), so the
#     server does not list it; the official listing of such cops is not known;
#   - the police map at a garage return, a restart and a disconnect;
#   - the client's other readers of the police test (0x14439d250, 0x1444163f0 at 0x14441661f).
