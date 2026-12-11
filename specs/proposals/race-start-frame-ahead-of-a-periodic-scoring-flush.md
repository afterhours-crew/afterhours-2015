# A race's countdown frame goes ahead of a periodic scoring flush of the same tick

Proposed for the owner's approval as a rule under the approved `specs/events/start-sequence.feature`
(`EVT-START-001`). No approved or draft file is changed. Round 37, lane touge (#409).

## Proposed scenario

    # Evidence [OBSERVED, INFERRED]:
    #   OBSERVED - round 37 join2 regression (server ef9b2a3f), case won-touge-014-twice, decode of
    #   its own wire: the second race's countdown frame is computed in the world tick at 272.700 s.
    #   A coalesced free-roam acquisition update (ghost 250, periodic scoring flush, 100 ms) was due
    #   in that tick; the world tick runs the scoring pass before the event step, so it queued first
    #   and took the 272.750 s host frame. The countdown's creation left at 272.800 s and the race
    #   clock (countdown state call m2) at 272.850 s, 50 ms later than in the first race (frame
    #   96.600 s, creation 96.650 s, clock 96.700 s) and than in the prior join on 0a378b15. The
    #   constructed client drives from the clock's arrival, so it drove 50 ms later against the
    #   host's start (272.965 s): finish 146,835 ms for 146,785 and 4,046 Style REP for 4,044.
    #   INFERRED - the rule this keeps is the E923 one: a periodic scoring flush yields to output
    #   already queued (`flush_scoring`). It only ran before the event step could queue its frame.
    #   The official host's order of a countdown frame and a periodic scoring update in one tick is
    #   not traced.
    @EVT-START-00X
    Scenario: A periodic scoring update does not delay the race's countdown frame
      Given the driver completes a road race's intro in a world tick
      And a periodic update of the driver's free-roam scoring is due in that tick
      When the server sends the countdown frame
      Then the countdown frame leaves in the first host frame after that tick
      And the scoring update follows it

## Not changed

- The scoring walks stay on the absolute 30 Hz world grid (native host model). A client whose
  inputs meet that grid on another phase still banks a different Style amount; that is the native
  behaviour, not a defect.
- Forced flushes (a fired graph event) and structural flushes (creations, deletions) keep their
  place in the scoring pass.
