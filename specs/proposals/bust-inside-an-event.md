# A bust inside an event ends the event with no result

Proposed for the owner's approval as an addition to `specs/police/pursuit-inside-events.feature`
(DRAFT), which is unchanged. That file and `specs/police/pursuit-bust.feature` (DRAFT) list
"what a bust does to an event the racer is in" as not specified; proposal scenario STY-OBJ-004
(`result-filter-objectives-and-result-messages.md`) states the objective side. No APPROVED
scenario states what a bust does to an event. Until a decision is made, no test cites a scenario
of this file.

Labels: TRACED (address), OBSERVED (capture, world time in seconds, row), READ (file and
line, or asset and node), RAN (script and output), INFERRED, CONSTRUCTED.

## Evidence

OBSERVED, official mro-easy, Crew 01's `time_trial_027_nar`, first attempt
(`local/amy-story-e1278/batch-post-amy/families-evidence/ph-mro-easy-tt027-fail.txt`, lines 1-60,
150-170, 230-330; world time in seconds; telemetry runs about 8 s apart):

- 498.438: the host creates timetrialgamemode 2246 with participantingamemodelogic 2247,
  eventtelemetrylogic, restarteventlogic 2250 and leaveeventlogic 2251 (498.646). Participant
  2243 is an AI racer (spawn-AI states s72/s73 at 499.446-499.548, its own Countdown and
  Waypoints at 511.449); it finishes at 594.947 (Waypoints m1, outro s64 m0).
- 579.451: escape mode 2926 (pursuit episode MRO ep2) starts inside the event.
- 608.949: the bust (mode entity 5 event [1]; s2 m0 on the cop; s1 m1 and s15 m0 on racer 377
  and on cop 1694).
- 620.948-621.147: the busted end row (s15 m1, s14 m0, s0 m3, s46 m1 on the cop; s15 m1, s14 m0
  on the racer; s0 m1, s0 m7); the client's s0 m0 on the escape mode at 621.195.
- 621.348, one row: the escape mode and its plbs deleted; the event's
  participantingamemodelogic 2247, restarteventlogic 2250 and leaveeventlogic 2251 deleted;
  participantincooldownlogic 3167 and addsetparticipantnoevent 3166 created; freeroamstatslogic,
  driverdetailslogic, isparticipantinfreedriveparticipantlogic, drivingdataacquisition,
  eventresultrep and alivestateplb deleted; waitingforgaragesequence 3173,
  garagestatslogic, suppressvoip, loading-screen presentation and lockvehicleinput created.
- 621.551, one row: GM s49 m0 (DNFTriggeredGameModeStateTransition), s7 m1 (Waypoints), s5 m0
  (final) on participant 377, then s0 m1 (no reference). No s0 m3 on the racer.
- 621.584: the client's GM s0 m0 [377]. 621.747: timetrialgamemode 2246 deleted.
- No event result follows; `Obj02 Time trial` stays active until the win at telemetry 804 s
  (gap-grounding PLAN.md correction 5; proposal STY-OBJ-004).

## Proposed scenarios (official behaviour)

```gherkin
  # Evidence [OBSERVED]: mro-easy 621.195 (client leave of the escape mode), 621.348 (escape mode
  #   and the event's in-game, restart and leave logics deleted, cooldown logic created),
  #   ph-mro-easy-tt027-fail.txt.
  Scenario: The event of a busted racer ends when the busted pursuit is removed
    Given a racer is racing in an event
    And the racer was busted and has finished the arrest results
    When the client leaves the busted pursuit and the host removes it
    Then in that update the host removes the racer's in-event, restart and leave logics
    And it starts the racer's event cooldown

  # Evidence [OBSERVED]: mro-easy 621.551 and 621.584, ph-mro-easy-tt027-fail.txt.
  Scenario: The busted racer leaves the event through the DNF-triggered transition
    Given the event of a busted racer has ended
    When the host sends the leave
    Then the racer gets the DNF-triggered transition, the end of its Waypoints state and the final state
    And the host releases the game mode without a separate release of the racer
    And no event result is reported
```

## What the server does

- `net::players::pursuits` (`advance_pursuit`): when a busted pursuit's mode is deleted (after the
  client's leave call) and the pursued racer is racing in an event, it queues
  `events::Input::Busted` for that racer.
- `net::players::events::event_busted`: the event's leave path (`Exit::Abandon`: the event logics
  go, the cooldown starts, `Step::Exiting` 100 ms later), with `Race::busted` set so the exit row
  has no s0 m3 on the racer. Nothing is reported to the story.
- Tests: `net::players::events::tests::installed::busted_in_event` (installed crew01
  `time_trial_027_nar`: exit row `[(49,0,p),(7,1,p),(5,0,p),(0,1,None)]`, no story request,
  `Obj02 Time trial` active) and `net::players::pursuits::tests::event_bust` (the mode's deletion
  queues the bust; a free-roam bust queues nothing).

## Differences and holds (named, not built)

- The leave row goes 100 ms after the logics' deletion (`FOLLOW_MS`, the leave choice's delay);
  officially 203 ms (621.348 to 621.551).
- In our installed drive the event's AI racer is still racing at the bust; officially it had
  finished 14 s before. Whether a bust with an AI still racing sends the racer's s0 m3, and what
  becomes of that AI, is in no capture (INFERRED: as above). Other families: INFERRED.
- NOT BUILT: the garage return that the official host starts in the 621.348 row
  (waitingforgaragesequence 3173 and the loading screen; the client's completion s0 m1 at
  630.059). The same return follows a free-roam bust (pursuit-bust.feature, "Not specified
  here": MRO ep2 row 31583, drag ep3 row 66286); the server builds it for neither. What starts it
  is not traced.
- NOT BUILT in the replay harness: a race anchor for MRO ep2 on `time_trial_027_nar`'s official
  race clock, its crossings and a race driver that stops on a bust, and so no story case plays
  this bust (task lane bust, round 25b).
