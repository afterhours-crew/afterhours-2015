# A cop without a car neither keeps a chase alive nor re-spots the racer

Proposed for the owner's approval as two additions to the DRAFT
`specs/police/pursuit-sight-escape-cooldown.feature`: PUR-ESC-022 after PUR-ESC-021 and
PUR-SPOT-018 after PUR-SPOT-006. The draft file is unchanged. Built by round 37, lane escape
(#409, owner Windows session cd24f46c: a Speeding pursuit stayed Active for 256 s and never
cooled down). Until a decision is made the tests cite this proposal, not a scenario.

Labels: TRACED (client image address, e1280 flat image, radare2), OBSERVED (capture),
READ (file), RAN (command and output), INFERRED, CONSTRUCTED.

## Proposed scenarios

```gherkin
  # Server: crates/server/src/pursuit/host.rs::Host::escape
  # Evidence [TRACED]: the escape update 0x14466c3e0 finds the near cop with 0x144663f10, which
  #   walks the escape state's list (+0x1d0) with the lambda 0x14465dae0. The lambda skips the
  #   racer and crashed cops, then reads the participant's vehicle (+0x220,
  #   0x14465db4f..0x14465db6f) and takes the next participant when it is null. Only a cop with
  #   a car can be the near cop, so a cop without one cannot keep the hidden time full.
  @PUR-ESC-022
  Scenario: A chasing cop without a car does not keep the hidden time full
    Given the allowed time has run out
    And the only cop on the CopMap has no car
    And every cop on the visibility map is still in state 0 (added, no report)
    When a host frame of dt runs
    Then the hidden time falls by dt

  # Server: crates/server/src/pursuit/host.rs::Host::spot
  # Evidence [TRACED]: the per-cop record 0x14466d640 reads the participant's vehicle (+0x220,
  #   0x14466d6d7). When it is null, the function jumps to 0x14466d802 with "seen" false and
  #   closeness 0. Then 0x14466d530 lowers the cop's spotted time.
  @PUR-SPOT-018
  Scenario: A cop without a car does not re-spot the racer, whatever it reports
    Given the pursuit is in cooldown
    And cop 1 has no car
    When the client reports that cop 1 sees the racer (method 2)
    Then cop 1's spotted time does not grow
    And the pursuit is not re-spotted
```

## Why

The server had a CONSTRUCTED rule: when the caller gave no distance for a chasing cop, that cop
counted as near in the escape update and as close and seeing in the re-spot. The traced client
code skips such a cop in both places. In the world loop, a cop without a distance has no car,
because `Population::cop_motions` lists every live cop car. The CONSTRUCTED behaviour stays only
for a caller that never supplies poses (`Host::posed` false), such as the session's no-pose tests.
That is when "the reports alone decide".

## Related, not changed: the spotter (PUR-ESC-008, PUR-VIS-005, PUR-VIS-009)

The entity's spotter `+0x1c8` is written in only three places among the ServerTargetVisibility
entity's functions: the constructor (0x144628590), method 4 (0x144634140: it stores the named
participant's weak token without a map check, or clears it on the null reference at 0x1446341c3)
and the destructor (0x1446295d5). The host's method 1, which removes a cop from the map,
leaves it. The escape update reads it through 0x14462d6f0, which returns null only after the
participant object is gone, and then checks only the crash detector (0x144607120, where an absent
entry reads false). A spotter that the client never clears therefore keeps the chase going on the
official host too, even after its cop has left the chase or lost its car. This
is the server's behaviour. Test `a_spotter_never_cleared_holds_the_chase_after_its_cop_left`
records it.

On the client, the sender is `ClientTargetVisibilityEntity::updateExternalSpotted`. Correction
(lane escape2): the event handler 0x14426c770 on event 0x72f6cc1d, named here before, belongs to
ClientDebugEnableAiOnLocalPlayerEntity and not to the visibility entity. The visibility entity's
per-frame manager update 0x1442707c0 sends method 4 whenever its chosen spotter changes (TRACED;
see `pursuit-spotter-whose-participant-is-gone.md`). Six method 4 calls appear in the official
decodes (OBSERVED). Each name is cleared 0.07-0.37 s later: drag ep4
cop 33 at +425.604 and +425.971, then +426.004 and +426.070; E1026 mode 985 cop 9 at 175.748 and
176.081. In drag ep4, cop 33's method 1 is at +424.697, and its car lives until +480.700
(`pursuit-cop-identities-drag-ep4-escape.json`, vehicle 797). In the owner's session, the server
deleted a dropped cop's car 0.15 s after the drop (1141) and 1.6 s after it (799). Lane escape2
traced the client: a car deletion that leaves the participant in place makes the client clear the
spotter on its next frame, and does not stop the clear. Official drops in drag ep4 lose their
cars 0.0-1.501 s after the drop in 7 of 12 cases. The session has no wire capture.
