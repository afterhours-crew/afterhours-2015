# Status: DRAFT (not approved)

Feature: Drive a gymkhana for score to its finish

  # Evidence [OBSERVED]: the official Amy Medium career capture (flow 21, decoded for issue #409 round 37; research scratch r37/build03-lane gymkhana-crossings.json) shows the ordinary Gymkhana 022 on host root 6938 and the story Gymkhana 022 on root 8013, both the gymkhanagamemode, telemetry event IDs 0xca928f60 and 0xe5fa8f82, and both speed-wall rows filed under 0xca928f60. The installed content (READ) gives both 43 checkpoints, one lap, no target and the SpeedWall_Gymkhana category with a score, REP and position row. The server's event preparation declined both before this change (probe prepare_gymkhana: Unsupported).
  @EVT-GYM-001
  Scenario: The story and the ordinary gymkhana can both be started, each under its own record
    Given the installation holds the story gymkhana of Amy's Build 03 and its ordinary version
    When the server prepares the events it offers
    Then both gymkhanas are offered with a start prompt as gymkhanas
    And the story version and the ordinary version keep separate event records
    And both file their speed-wall rows under the ordinary gymkhana's event

  # Evidence [OBSERVED]: the same capture: at both starts the host creates the drift intro, then the countdown sequence with one gymkhana score logic for the driver and the driving style; no sound or result-tracking logic is created. Owner 253 passes all 43 checkpoints in each race; the finish crossing (checkpoint 42) is at 142.070 s (ordinary) and 120.858 s (story), and the result analysis, awards and outro follow it. The score logic's field 5 already holds the wall score (30,947 and 38,802) with field 6 at 0 before the finish. [READ] The score logic's fields 5 and 6 are its bank and running chain, as in the touge's. [OBSERVED] the official story gymkhana also published a second participant (persona 0, ID 8005) whose 40 checkpoint calls continue after the driver's finish; the installed story gymkhana authors one opponent and the ordinary one none (READ). How the result analysis places a driver against that opponent is not traced. [INFERRED] A decision was made to place the driver who reaches the last checkpoint first, as both official drivers were, until that trace exists. [READ] Both gymkhanas author a 150 s EventTime; both official finishes came before it, so what it ends is not observed and it does not end the gymkhana here.
  @EVT-GYM-002
  Scenario: The gymkhana finishes at its last checkpoint with the driver's score
    Given the driver has started a gymkhana after the drift intro and the countdown
    When the driver passes the last of its checkpoints
    Then the server ends the gymkhana for the driver and presents its result analysis, awards and outro
    And the driver's score is the banked score plus any chain still running
    And the driver is placed first

