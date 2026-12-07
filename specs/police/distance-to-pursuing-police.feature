# Status: DRAFT (not approved)

Feature: Distance to pursuing police

  # Server: crates/server/src/pursuit/session.rs::Session::chase_frame
  # Evidence [TRACED, OBSERVED]: ChaseInterface publishes the shortest car-to-car distance.
  # Drag pursuit 2 reports the distance in 1,730 updates over 173 seconds.
  @PUR-HUD-DST-001
  Scenario: Only officers in the pursuit count toward the closest distance
    Given two officers are chasing the racer and an idle patrol is closer than either
    When the nearest pursuing officer is 13 metres from the racer
    Then the next update reports a closest officer distance of 13 metres

  # Server: crates/server/src/pursuit/session.rs::Session::chase_frame
  # Evidence [OBSERVED]: The distance keeps changing throughout all 150 updates of drag pursuit 2's second cooldown.
  @PUR-HUD-DST-002
  Scenario: The closest officer distance keeps updating while the racer is hidden
    Given the racer is in cooldown with an officer still in pursuit
    When that officer moves farther away
    Then the next update reports the new distance to the officer

  # Server: crates/server/src/pursuit/session.rs::Session::chase_frame
  # Evidence [OBSERVED]: Four MRO pursuits keep sending the nearest distance for 2.6 to 3.7 seconds after the escape.
  @PUR-HUD-DST-003
  Scenario: The closest officer distance stays current until the chase closes
    Given the racer has escaped and the pursuit result is still on screen
    When the officer from that pursuit moves away
    Then the next update reports the new distance to that officer

  # Server: crates/server/src/pursuit/session.rs::Session::far_cops
  # Evidence [TRACED, OBSERVED]: CopAudioInterface counts cars strictly outside the installed 40 metre radius.
  @PUR-HUD-FAR-001
  Scenario: An officer at the siren radius still counts as nearby
    Given two officers are pursuing the racer and one is already outside the 40 metre siren radius
    When the other officer moves from exactly 40 metres away to just beyond 40 metres
    Then the number of distant officers rises from one to two

  # Server: crates/server/src/net/players/pursuits.rs::PlayerListener::advance_pursuit
  # Evidence [OBSERVED]: The second officer joins at 58.71 metres in MRO pursuit 3 and the count rises to two.
  @PUR-HUD-FAR-002
  Scenario: A distant officer joining the pursuit raises the count
    Given one distant officer is chasing the racer and a second distant officer is on patrol
    When the second officer joins the pursuit
    Then the join update shows two distant officers

  # Server: crates/server/src/pursuit/session.rs::Session::end_row
  # Evidence [OBSERVED]: Fourteen completed original pursuits report zero distant officers with the end of the chase.
  @PUR-HUD-FAR-003
  Scenario: The distant officer count clears when the chase is over
    Given the racer is escaping from one distant officer
    When the chase closes
    Then the chase-over update shows zero distant officers
