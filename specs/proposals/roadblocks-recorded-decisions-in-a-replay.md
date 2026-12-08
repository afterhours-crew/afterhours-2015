# A replay of a recorded drive may be given the official host's roadblock decisions

Proposed for the owner's review. No spec file is edited by this proposal. It asks for a new rule beside the draft `specs/police/roadblocks.feature` and `specs/police/roadblock-pursuit-lifecycle.feature`, and it changes nothing those files say about a server that is played on.

## Why

Which roadblock the official host deployed for a pursued racer, when, and how long it stood, depended on three things a replay of one recorded driver does not have: the position of its random generator (every draw of the whole session, other racers' included), the cars of every driver near each site (see `roadblocks-ai-vehicles-near-a-site.md`), and whichever records and cars of its session kept a roadblock standing (the recordings hold some rows of other racers; they were not tested against these roadblocks). A replay of a recorded drive repeats the recorded driver's path, and that driver steered through the roadblocks the official host had put up. The decisions themselves are in the recording: the roadblock state messages of the districts' police scenes.

A decision was made on 2026-12-08 to give those rows to the replay as recorded input, labelled as such, never invented and never tuned.

## Proposed rule

1. A server that is started to be played on never reads recorded roadblock decisions. Nothing a game client sends, and no start option or configuration file, can supply them. Its roadblocks come from its own random draws and its own traffic, police and racers, exactly as the roadblock specs say.
2. Only a program that drives the server's world loop itself (the replay harness) can supply them, per pursuit of the session in the order the pursuits are created.
3. For a pursuit that has recorded decisions:
   - a put-away roadblock is deployed for the pursued racer only when a recorded decision names it, in the first scan from 0.25 s (half a scan period) before the decision's recorded time in which the deploy check offers it to the racer; no random draw is taken;
   - the cars of drivers the game controls do not keep a roadblock from being offered (the official host's own cars are already part of its decision); a human player's car within 100 m still does;
   - a roadblock a decision deployed stays until the recorded time of the site's next state message, and is then put away;
   - a roadblock the official host's rows show deployed with no fine on the pursued racer is deployed at its recorded time with no fine and put away at its recorded time; driving through it is a smash like any other;
   - when the pursuit ends, the roadblocks still held are left to the ordinary removal rules.
4. The deploy check, the scan period, reservations, the racer's record and cooldown, the deployment and smash offences and their fines are unchanged.
5. The server itself counts, per pursuit in the order it saw them begin, the decisions taken and left and the standing rows held and released. The harness puts those counts in its report, and a case fails unless the pursuit it names took every row and no other pursuit took any.
5. A pursuit the input gives nothing for runs on the server's own draws.

## Proposed scenarios

    Scenario: Recorded decisions deploy exactly the recorded roadblocks
      Given three Smashable roadblocks that are put away, each 300.0 m ahead of a pursued racer whose heat index is 10
      And the replay has given recorded decisions for the second at 1.0 s and the first at 2.6 s of the pursuit
      When the scans of the first 6 seconds run
      Then the second roadblock is deployed by the scan at 1.0 s and the first by the scan at 2.5 s
      And the third is never deployed
      And the racer's RoadblockDeploy offence is reported twice
      And no random draw is taken

    Scenario: A recorded decision waits until its roadblock is offered
      Given a put-away Smashable roadblock 80.0 m ahead of a pursued racer
      And a recorded decision for it at 1.0 s of the pursuit
      When the racer is 110.0 m from it from 2.0 s on
      Then the scan at 2.0 s deploys it

    Scenario: A decided roadblock stands until its recorded removal
      Given a roadblock deployed by a recorded decision whose site's next recorded state message is at 6.0 s
      When the pursued racer is more than 600 m away from 3.0 s on
      Then the roadblock is put away at 6.0 s and not before

    Scenario: A roadblock deployed with no fine on the racer is smashed like any other
      Given the recorded input holds a Smashable roadblock deployed from 1.0 s to 3.0 s with no fine on the pursued racer
      When the pursued racer drives through it at 2.5 s
      Then the racer's RoadblockSmash offence is reported and no RoadblockDeploy offence

    Scenario: A server that is played on has no recorded decisions
      Given a server started from its own command line
      Then its roadblocks are rolled for with its own generator whatever a client sends

## Evidence

OBSERVED, in the two official recordings with roadblock deployments:

- Outlaw 02 roadblock escape: 11 deployments for the racer; no other state-2 row in the episode. With those rows the server's manager, on the recorded driver's poses, reports the 11 deployment offences and the two smashes at the official rows.
- Outlaw 01 final chase: 38 deployments for the racer and 64 other state-2 rows with no fine on the racer. For whom the official host deployed those 64 is not known: another racer of its session, or the same racer again (the server's traced rule fines only a record's first deployment of a roadblock, and 26 of the 64 are at sites with an earlier fined deployment in the episode). The recorded driver was fined for four smashes. Two of the four roadblocks stood at times at which the server's manager, holding only this racer's record, has none standing: D2 selector 88, fined at +649.9 s, has a later state-2 row with no fine (at +873.9 s, smashed at +924.4 s), and D2 selector 82, deployed for the racer at +705.4 s, stood for 273 s and was smashed at +860.7 s, long after a manager with only this racer's record puts it away.
- In the replays of both episodes with the recorded input, the deployment and smash offences equal the official rows (38 and 4; 11 and 2).

CONSTRUCTED: the scan that takes a decision (the nearest to its recorded time, or the first later one that offers the site), and leaving held roadblocks to the ordinary removal when the pursuit ends.

The server tests are `pursuit::roadblocks::tests::recorded_decisions` and `net::players::pursuits::tests::the_world_loop_takes_roadblock_deployments_from_recorded_decisions`. The private research note is "Pursuit specification", section 11.64.

## Not covered

Reservations the official host made for other racers' races (state 4 rows) are used only as the end of a roadblock's standing time. A roadblock still standing at the pursuit's creation is carried from time 0 (neither episode has one); earlier state messages are not replayed. Which record or car of the official session kept each roadblock standing is not established.
