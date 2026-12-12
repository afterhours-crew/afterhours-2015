# A spotter whose participant is gone no longer keeps a chase alive

Proposed for the owner's approval as one addition to the DRAFT
`specs/police/pursuit-sight-escape-cooldown.feature`: PUR-ESC-023 after PUR-ESC-009. The draft
file is unchanged. Written by round 37, lane escape2 (#409, owner Windows session cd24f46c: a
Speeding pursuit stayed Active for 256 s and never cooled down). Lane escape2 did not change
the server.

Status: IMPLEMENTED on branch `feature/lane-esc023-20261212` (round 37, lane esc023) under the
owner's standing direction of 2026-12-12 for changes that match traced official behaviour. NOT
approved: no approval stamp, the draft feature file is unchanged, and this proposal stays the
record. The world loop's pursuit pass clears the spotter when the world no longer has the named
participant's object (`net/players/pursuits.rs`, `Host::participant_deleted`); a departure keeps
the participant and the spotter. Tests (not citing the ID, which no feature file has yet):
`net::players::pursuits::tests::spotter_gone` (the deletion, a living spotter, a car-only
departure held until the client's null).

Labels: TRACED (client image address, e1280 flat image, radare2 6.2.0, `-m 0x140000000`),
OBSERVED (capture or fixture), READ (file), INFERRED.

## Proposed scenario

```gherkin
  # Server: crates/server/src/pursuit/host.rs::Host::escape (step 3) and the session's removal
  #   of a gone participant (crates/server/src/net/players/pursuits.rs, the `gone` set).
  # Evidence [TRACED]: method 4 (0x144634140) stores the named participant as a weak token in
  #   +0x1c8. The escape update reads it through 0x14462d6f0, which returns null once the
  #   participant object is gone ([+0x1c8] -> [token] == 0). Then step 3 does not hold.
  # Evidence [TRACED, client]: the client never clears a spotter whose participant object is gone.
  #   Its per-frame update (0x1442707c0) compares the newly chosen spotter with the cached token
  #   (+0x1c8 at 0x14427092c). A cached participant that is gone reads as null, so "nobody" equals
  #   the cache and no method 4 is sent (0x14427094d -> 0x1442709d9).
  @PUR-ESC-023
  Scenario: A spotter whose participant is gone does not keep the hidden time full
    Given the allowed time has run out
    And no cop sees the racer and no chasing cop is within 250 m
    And the client named participant 1041 as the spotter (method 4)
    And the host has since deleted participant 1041, and the client sent no null reference
    When a host frame of dt runs
    Then the hidden time falls by dt
```

## The gap in the server today (READ)

`Host::spotter` is an `Option<u16>`. Only `Report::Spotter` writes it (host.rs line 779). Step 3
holds on `self.spotter.is_some_and(|s| !self.crashed(s))`, and `crashed` reads false for a
participant with no detector entry. `Report::CopRemoved` and the session's `gone` set (seeing,
hidden map and listed cops whose participant the population no longer has) leave the spotter
alone. So if the server deletes the named participant, the hidden time stays full until the
session ends. Two paths delete a cop's participant: `Population::remove_car`, used by "cop
stowed: outside every participant view" and "cop retired". The departure path ("car and actor
deleted, participant held") does not.

The client's spotter candidates are the cops of *other* participants' chases (see below). So a
cop the server soft-chases onto an AI racer, then stows, is a candidate for this gap. Owner
session cd24f46c (OBSERVED, server.stderr.log): `soft chase granted cop=1041 vehicle=1062
racer=1060` at 08:46:51.283, then `cop stowed: outside every participant view cop=1041` at
08:47:54.328, with no soft-chase release in between. That is 28 s before the disconnect at
08:48:22.631. The log has no method 4 rows, so whether 1041 was the client's spotter at that
moment is unknown. In any case this path cannot account for the 230 s of hold before 08:47:54.
The same log (OBSERVED, review) has only two other soft chases in the pursuit: cop 658 on racer
706 (granted 08:44:06.976, released 08:45:54.733, car and actor deleted 08:45:54.984) and cop
762 on racer 736 (08:44:12.429 to 08:45:09.424, car deleted 08:45:10.025), both with the
participant held. So from 08:45:54.984 to 08:46:51.283 no other chase had a cop with a car, and
(INFERRED from the candidate set above) the client could name no spotter. The hold in those
56 s cannot be step 3; it needs step 4 (a chasing cop with a car within 250 m) or step 2 (a
roadblock within 40 m), or the escape update did not run at all (the log cannot tell).

## What the client does (TRACED, this lane)

The sender is the update of the ClientTargetVisibilityEntity manager, not an event handler.
`ClientTargetVisibilityEntity` is constructed at 0x144266dd0 (vtable 0x1421bcfc0, getType
0x14426d620 -> type info 0x143031060). Its vtable slot 4 (the event handler) is the default
0x143293240. In the escape game mode's EBX the entity has link connections only (READ,
`gameplay/cops/gamemodes/escapegamemode`, object 39): EscapeGameModeState, CooldownGameModeState,
CopRange and PursuitInterface link to it, and it has no event connection. Its three RPC invokers
sit in the net sub-object at +0x30 (init 0x144270f40): visibleFromParticipant (+0x170),
hiddenFromParticipant (+0x188) and updateExternalSpotted (+0x1a0). These are selector 46 methods
2, 3 and 4.

The type info 0x143031060 is zero in the flat image (filled at run time), so the class is
named by two other facts (TRACED, review): the constructor stores the net sub-object vtable
0x1421bd078, whose slot 3 is the invoker init 0x144270f40 with the
`ClientTargetVisibilityEntity::...Invoker` names, and the manager vtable 0x1421bd788 (slot 2 =
0x1442707c0) is installed by the factory at 0x144266f00, which registers the name
"ClientTargetVisibilityEntity".

The update runs once per frame for each entity (0x1442707c0) whose target participant (+0x1c0)
exists and passes the check 0x14411c680 on the entity's +0x48 (not read). If the target has no
vehicle, steps 1 and 2 are skipped and the result is "nobody", so step 3 clears a cached
spotter (0x144270853 -> 0x14427092c with the result 0).

1. Each tracked cop (list +0x1d8). If the cop's participant is gone, the entry is erased and
   nothing is sent (0x1442708bf-0x144270908). Otherwise 0x144271e70 sets state 2 when the cop's
   vehicle (participant +0x1e0, 0x144013640) exists and the pair test 0x1442624b0 passes (its
   body was not read; INFERRED line of sight). In every other case it sets state 1, including
   when the car is gone. A change to 2 sends method 2 and a change to 1 sends method 3. After one
   method 2 in a frame, the rest of the list waits for the next frame.
2. The spotter, 0x144271b20. It walks the participants of a linked object (+0x1b8, map +0x2a8 via
   0x14426cc60), skips every object whose participant (+0x80) is the target itself, i.e. the
   target's own chase (0x144271c2d-0x144271c6e), and goes through each other one's list (+0x88..+0x90,
   24-byte records with a participant token at +8). It keeps the nearest participant that is
   alive, has a vehicle, is within 200 m (squared distance <= 40000.0, 0x141fa2310) and passes
   0x1442624b0.
3. If the result differs from the cached token (+0x1c8), method 4 is sent with the result,
   which is the null reference when nobody qualifies (0x144270956 -> 0x144268350), and the cache
   is updated.

Consequences:
- A spotter whose **car** is deleted while its participant stays is cleared on the next client
  frame, because a candidate with no vehicle is skipped. The server's departure ("car and actor
  deleted, participant held") therefore makes the client clear the spotter. It does not stop
  the clear.
- A spotter whose **participant** is deleted is never cleared by the client. The official host
  needs no clear, because its weak token goes null at the same moment (0x14462d6f0).
- A seeing cop whose car goes is reported hidden (method 3) on the next frame. A seeing cop whose
  participant goes is dropped silently, with no method 3.
- INFERRED: the candidate lists are the cops of other participants' chases. This matches the only
  official case: drag ep4's cop 33 was named at +425.604, 0.907 s after racer 103's pursuit took
  it at +424.697 (`other-pursuits-drag-ep4-escape.json`). Which object +0x1b8 links to was not
  traced.

Correction: lane escape's report (and the earlier proposal
`pursuit-lost-sight-cops-without-a-car.md`) named 0x14426c770 on event 0x72f6cc1d as the sender.
That handler sits only in the vtables 0x1421bdb18 and 0x1421bdc18 (getType 0x14426d5a0 and
0x14426d580), which belong to ClientDebugEnableAiOnLocalPlayerEntity and
ClientDebugDroneEnableAiOnLocalPlayerEntity (ctor 0x14426668d). It drives their
localParticipantEnableAi, DisableAi and DeactivateAiState invokers at +0x170, +0x188 and +0x1a0.
0x72f6cc1d is a common input event: the image compares against it at 28 sites. The constructor that lane read
(0x144266010, vtable 0x1421bc868, getType 0x14426d510) is ClientCopDispatchManagerEntity's.

## Why no dropped-cop car lifetime (OBSERVED, considered and not proposed)

Official drag ep4, the delay from a cop's drop (TargetVisibility method 1, `pursuit-sight-drag-ep4.json`)
to its car's deletion (`pursuit-cop-identities-drag-ep4-escape.json`): 1632 0.000 s; 5426, 4047
and 8146 0.102 s; 5354 0.301 s; 6586 0.599 s; 5698 1.501 s; 4355 4.102 s; 4046 24.405 s; 33
56.003 s; 5386 66.101 s; 5391 67.704 s. Drag ep3: 3067 0.412 s. Cop 33's 56 s is the time racer
103's pursuit held it: from +424.697 to the officer's pool removal at +480.897, with the car
deleted at +480.700. The owner session's 0.154 s (1141) and 1.645 s (799) fall inside the
official range. There is no single official delay to copy, and per the trace above a car
deletion makes the client clear the spotter. So the lifetime is not the cause.

## A test that separates the two explanations

- (a') stale spotter: a session-level test that names participant X by method 4, has the
  population delete X's participant (stow or retire) with no null reference, and expects the
  cooldown 4.0 s after the allowed time (PUR-ESC-023). It fails on the server today. In a live
  log, the signature is a method 4 name with no later null, then a stow or retirement of that
  participant, then a hold with no cop within 250 m.
- (b) a genuinely near live car: the per-walk hold reason shows step 4 (a chasing cop with a car
  within 250 m while a cop sees), or step 3 with a spotter that is alive and has a car. The
  method 4 name repeats with no null while that car stays within 200 m.
- The owner log has no method 4 rows and no per-walk hold reason, so it cannot separate the two.
  Codex's escape-gate diagnostics (pursuit.escape_sample) plus a method 4 log line would.
