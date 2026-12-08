# A car driven by the game near a roadblock site keeps it from being deployed

Proposed for the owner's review of the draft `specs/police/roadblocks.feature`. The draft is not edited by this proposal. It says that "a player" is the car of any human in the session, and that a put-away roadblock is not rolled for while a player is within 100 m of its centre (`PUR-RBL-SCAN-003`, `PUR-RBL-SCAN-005`). New evidence shows that the cars of drivers the game controls count as well: traffic, police and computer-driven racers.

## Proposed rule

A put-away roadblock is not rolled for, and takes no random draw, while the car of any driver in the session is within 100 m (MinDistanceToPlayer) of its centre. This holds whether a human or the game drives the car. The comparison is strict: a car at exactly 100 m or farther does not prevent the roll.

A queued removal is different and stays as the draft has it (`PUR-RBL-REM-004`): only a human player's car within 100 m makes a deployed roadblock wait.

## Proposed scenarios

    Scenario Outline: A roadblock with a traffic car <distance> m away <outcome>
      Given a Smashable roadblock that is put away, 300.0 m straight ahead of a pursued racer whose heat index is 10
      And a car driven by the game is <distance> m from the roadblock's centre
      When a scan runs
      Then the roadblock <outcome>

      Examples:
        | distance | outcome                                                    |
        | 99.0     | is not rolled for, takes no random draw and stays put away |
        | 101.0    | is rolled for                                              |

    Scenario: A roadblock deploys in the first scan after the traffic car has left
      Given a Smashable roadblock that is put away, 300.0 m straight ahead of a pursued racer whose heat index is 10
      And a car driven by the game stands 50.0 m from the roadblock's centre
      When the car moves to 150.0 m from the roadblock's centre
      Then the next scan deploys the roadblock and reports the racer's RoadblockDeploy offence

    Scenario: A queued removal does not wait for a traffic car
      Given a deployed roadblock whose removal is queued with no deadline
      And a car driven by the game stands 50.0 m from the roadblock's centre
      And no human player's car is within 100 m of it
      When the next update runs
      Then the roadblock is put away

## Evidence

TRACED, in the game client's host code:

- The scan's skip for a put-away roadblock is 0x14474d5f0. It walks the manager's set of drivers (`[manager+0x90]`, begin `+0x10`, end `+0x18`) with 0x144746480. For each driver the walk reads only the driver's vehicle (`+0x220`), takes its position and compares the squared distance to the roadblock's centre with MinDistanceToPlayer squared (`[manager+0x16c]`, written at 0x14474eab0 from the settings). It does not test whether the driver has a human player.
- The removal's walk of the same set, 0x14474a6d0, does test it: `cmp qword [rcx + 0x218], 0` at 0x14474a715 skips a driver without a player before the distance comparison. The state message's send, 0x144031e10, tests the same field. The set therefore holds drivers without a player, and only the removal and the send leave them out.
- The set comes from the instance game mode's driver list (`gameplay/gamemodes/instancegamemode`: the cops prefab's link 0x4012c55a and the traffic manager's link both go to the same ParticipantSetList).

OBSERVED, in the two official recordings with roadblock deployments (Outlaw 01 final chase, 38 own deployments; Outlaw 02 roadblock escape, 11):

- At none of the 49 deployments does the recording show another vehicle within 100 m of the deployed roadblock. The nearest are 100.2 m and 102.8 m away.
- One Static roadblock in the Outlaw 02 chase was offered by the deploy check for seven and a half seconds while a traffic car stood 84 m from it and then drove off. It deployed in the scan in which the host's view of that car reached 100.18 m.
- One Smashable roadblock in the Outlaw 01 chase deployed one second after the deletion of a car that had stood 63 to 67 m from it.
- In the Outlaw 02 chase the deploy check offered a roadblock with a non-zero chance 909 times (one roadblock in one scan). In 353 of them a recorded vehicle was within 100 m. None of those 353 deployed; all 11 deployments are among the other 556.
- The four roadblocks the solo server deployed and fined a smash for in the Outlaw 01 chase, where the official host deployed none (D4 selector 57, D1 selectors 65, 53 and 59), each had a recorded vehicle within 100 m of the site in every offered scan of the last 6 to 21 seconds before the driver crossed it (20 to 67 m at the last one).

The server tests are `pursuit::roadblocks::tests::ai_vehicles` and `official_deploys_have_no_recorded_vehicle_within_min_distance`. The private research note is "Pursuit specification", section 11.63.

## Not covered

Which game-driven cars belong to the manager's set when several instances exist is not traced. Every recorded case is consistent with every car the recording client was shown.
