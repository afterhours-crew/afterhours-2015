# Traffic and police dispatch update on their own cadence, whatever output is waiting

Proposed for the owner's approval as one addition to the approved
`specs/traffic/ambient-traffic.feature` (after `TRF-POP-001`) and one to the draft
`specs/police/police-patrol-and-dispatch.feature`. Neither file is changed.

Reason: the server holds its traffic and police population update back on every world tick on
which output for the driver is still waiting (`PlayerListener::ai_busy` in
`crates/server/src/net/players/traffic.rs`, a CONSTRUCTED pacing rule). The client's host code has
no such wait in the two updates read below. In the Outlaw 01 finale replay (lane-queue run A,
8 December 2026) the server held the update on 7,698 world ticks of about 41,000.

The server does not do what the scenarios say yet, and taking the wait out alone is not the fix:
in a trial without it (lane-queue run C) the session's unsent replication grew to 13-15 sections
at +1,323 s of the finale and two periodic pursuit fines left 0.55 s late and 0.55 s early
(official spacing 5.0 s). The traced cadence needs an output path that keeps up with it.

## Proposed scenarios

    # Evidence [TRACED]: ServerTrafficManagerEntity's updater 0x14465a2e6-0x14465a36b walks its
    #   entities; for each one whose flag bit 3 of `[entity+0x18]` is set it counts update passes
    #   in the word at `[record+0xa]` against the interval word at `[record+8]` and, when the count
    #   reaches the interval, calls the update 0x14465b120 with dt = interval x 1/30 s (the constant
    #   0x3d088889 at 0x141fb5440). The update 0x14465b120 refreshes each player's entry
    #   (0x14465b185-0x14465b594) and then always runs the traffic system 0x144130e20 with that dt
    #   (0x14465b59a-0x14465b5a6). Neither function reads a connection, a ghost queue or a send
    #   state. NOT TRACED: the inside of 0x144130e20 and the engine code above the updater.
    @TRF-UPD-001
    Scenario: Traffic is updated on its own cadence while earlier output for the driver is still waiting
      Given a driver is in free roam with traffic switched on
      And output the server produced earlier for that driver has not been sent yet
      When the next traffic update is due
      Then the server runs that traffic update

    # Evidence [TRACED]: the CopDispatchManager's updater 0x14460e960 (slot +0x40 of the vtable at
    #   0x1422b99c8) applies its pending additions and removals (0x14375e1f0) and calls the update
    #   0x144616330 for every manager on every pass. The update runs the spawn loop 0x144618160 and
    #   the despawn 0x144618920 whenever the manager's WorldInstancing list is not empty
    #   (0x144616359-0x14461636c) and the AiParticipantManager it links (`[manager+0x380]`, class
    #   data name "AiParticipantManagerEntityData") has a non-zero dword at `+0x58+0x118`
    #   (0x144616372-0x144616389, getter 0x14411c680). The despawn hands the view test 0x144607d20
    #   the translation of the cop's vehicle entity transform as it stands in that update
    #   (0x1446189be-0x144618a0e). No connection, ghost queue or send state is read.
    #   NOT TRACED: what the dword at `+0x58+0x118` means (the same getter is used on the traffic
    #   manager itself at 0x14465b02f) and the engine code above the updater.
    @PUR-DSP-UPD-001
    Scenario: Police dispatch is updated on every update pass while earlier output for the driver is still waiting
      Given a driver is in free roam and the police dispatch manager has cops to place or remove
      And output the server produced earlier for that driver has not been sent yet
      When the next police dispatch update is due
      Then the server runs that update's placements and removals
