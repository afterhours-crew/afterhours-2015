# Status: APPROVED 2026-12-07 f5f74377c8c30fb6

Feature: Score drift trials and rank drift contests

  # Evidence [OBSERVED]: E1288 drift-trial rewards and the installed Drift Trial 023 narrative variant. The test supplies scores where the score logic banks them and drives the real event finish.
  @EVT-DRF-001
  Scenario: The drift trial uses the banked drift score at the finish to choose the reward
    Given a drift trial defines a score target and passed and failed reward tiers
    When the driver finishes with a score just below the target or exactly on it
    Then the server reports the banked score and pays the failed tier below target and the passed tier at target

  # Evidence [OBSERVED]: E1026 reports a loss and a win in the four-car story Drift Contest 029. The two score arrangements exercise the installed event.
  @EVT-DRF-002
  Scenario: Finishing places in a drift contest follow the participants’ banked scores
    Given a timed drift contest has the driver and three opponents
    When the contest timer expires with the driver scoring above everyone or below everyone
    Then the server reports first or fourth place respectively and grants the corresponding cash and event REP
