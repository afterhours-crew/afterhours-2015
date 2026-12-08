# A tailing cop joins a pursuit only when it faces the racer

Proposed for the owner's approval as two additions to the draft
`specs/police/pursuit-cops-joining-and-dropping.feature`, after `PUR-COP-JOIN-006`. The draft
file is unchanged. `PUR-COP-JOIN-001` stays as written for a cop that is not tailing a racer.

Reason: the client's join is a branch of the same function that starts a pursuit, behind that
function's facing check. `PUR-TRG-REF-002` states the check for a pursuit's start only. The
server joined every reported cop, and in the Outlaw 01 finale it added an officer the official
host never added. The server now applies the check to joins as well (`pursuit::Tracker::sighting`).

## Proposed scenarios

    # Evidence [TRACED, OBSERVED]: TRACED - a sighting enters startPursuit 0x1446357d0 with action 20
    #   (0x14463576d-0x144635787 in its caller 0x144635710). The facing check for a cop in the
    #   tailing set (0x14462f4d0 at 0x1446358c1; dot(racer position - cop position, cop forward) >
    #   the constant at 0x141f5a0c0, 0x144635997-0x1446359c3; skipped only for actions 4 and 6,
    #   0x14463594e) returns before the function looks up the racer's pursuit (0x144635a1a) and so
    #   before both its creation branch (0x144635c5d) and its join branch (0x144635dcd).
    #   OBSERVED - drag ep4, racer 401 in pursuit 6328: cop 5147 asks to tail roaming rival car 6799
    #   at +1291.534 and +1296.711, then reports the racer eleven times from +1298.002 to +1306.006
    #   with the racer behind it (dot -16.20, -47.07, -46.10, -35.86, -28.53, -22.60, -15.74, -9.48,
    #   -2.19, -19.40, -57.81) and is never added to the pursuit. Cop 1947, after asking to tail
    #   rival car 2825 at +671.842 and +677.011, reports the racer at +678.640 facing it (dot
    #   +53.08) and joins at +678.799; cop 2859, after asking to tail rival car 6343 at +1205.768,
    #   reports at +1241.507 (dot +11.53) and joins at +1241.610. INFERRED - the official host
    #   granted the three tail requests (the rule of PUR-DSP-TAIL-001); its goal rows for cop 5147
    #   are not in the decode.
    @PUR-COP-JOIN-007
    Scenario Outline: A cop tailing another racer joins the pursuit only when the pursued racer is ahead of it
      Given the pursuit's heat is 2
      And cop A is the only chasing cop
      And cop B is tailing another racer
      And cop B is at (0, 0, 0) m and faces along +Z
      And the pursued racer is at <racer position> m
      When the client reports that cop B sights the pursued racer
      Then <result>

      Examples:
        | racer position | result                    |
        | (0, 0, 10)     | cop B is a chasing cop    |
        | (0, 0, -10)    | cop B is not a chasing cop |
        | (10, 0, 0)     | cop B is not a chasing cop |

    # Evidence [TRACED]: as PUR-COP-JOIN-007; the refused report returns at 0x1446359c5 without
    #   reaching the pursuit's record, so nothing of the pursuit changes.
    @PUR-COP-JOIN-008
    Scenario: A refused report by a tailing cop changes nothing in the pursuit
      Given the pursuit's heat is 4
      And cop A is the only chasing cop
      And cop B is tailing another racer and the pursued racer is behind cop B
      When the client reports that cop B sights the pursued racer
      Then the CopMap is not sent again
      And no CopJoin fine is charged
      And cop B keeps tailing its racer

## Evidence held with the change

- Disassembly listing: research workspace `police-r5-trace/trigger/dis/1446357d0.txt` (the
  function) and lane-cast `dis-144635710.txt` (the caller and its action 20).
- Recorded poses and the facing values of all 90 reports of racer 401 in drag ep4: lane-cast
  `facing-all.tsv`, produced by `facing.py` from the grounding's `poses-r14f1/drag-ep4.tsv`.
  Every one of the 17 official joins either faces the racer or follows no tail request for a
  racer's car.
- Tests: `pursuit::tracker::tests::a_refusing_cop_does_not_join_the_pursuit` and
  `drag_ep4_tailing_cops_join_only_when_they_face_the_racer`. Both fail on the server before the
  change.

## Not proposed here

The same function refuses a join by a cop that already belongs to another racer's pursuit while
the reported racer has one of its own (0x144635b9c-0x144635bb5), and lets a racer with no pursuit
take such a cop for a new one (0x144635bbb-0x144635c4a). One driver cannot reach either branch.
They are recorded in the research note for the work on several drivers in one session.
