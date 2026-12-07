# Status: DRAFT (not approved)

Feature: Outlaw messages after a pursuit

  # Server: crates/server/src/net/players/pursuits.rs::PlayerListener::report_pursuit
  # Evidence [OBSERVED, INFERRED]: the fines objective's two filters select its escape reply. The original chase with 810 in fines received that reply on completing the objective.
  @PUR-OBJ-MSG-001
  Scenario: Escaping with at least 750 in fines earns the Outlaw's escape message
    Given the first Outlaw fines objective is active
    When the racer escapes with less than 750 in fines
    Then the objective stays active and the phone gets no escape message
    When the racer escapes with at least 750 in fines
    Then the racer receives the escape message with the objective completion
    And later escapes leave just one copy in the racer's inbox

  # Server: crates/content/src/progression/pursuits.rs::Reader::feedback
  # Evidence [OBSERVED, INFERRED]: arrests and surrenders select the lost branch of each invitation-gated objective. Each branch has its own unique phone sender.
  # The three original loss replies travelled with the outcome. Exact network-frame timing across the account commit remains unverified.
  @PUR-OBJ-MSG-002
  Scenario Outline: Losing a pursuit sends the retry message for the active Outlaw objective
    Given the racer's active Outlaw objective is <objective>
    When police arrest the racer or the racer surrenders before reading the invitation
    Then the phone gets no retry message
    When the racer reads the invitation and loses another pursuit by arrest or surrender
    Then the racer receives the retry message for <objective> and the objective stays active
    And later losses leave just one copy of that message in the racer's inbox

    Examples:
      | objective                           |
      | escape after a two-minute chase     |
      | escape with at least 2,500 in fines |
      | smash two roadblocks and escape     |

  # Server: crates/server/src/progression/pursuits.rs::Content::pursuit_reports
  # Evidence [OBSERVED, INFERRED]: the two-minute objective checks the duration on an escape. The recorded short surrender received the lost message.
  @PUR-OBJ-MSG-003
  Scenario: Escaping too soon and surrendering earn different replies
    Given the racer has read the invitation to escape after a two-minute chase
    When the racer escapes before two minutes are up
    Then the phone gets the message explaining the chase was too short
    And the two-minute objective stays active
    When the racer instead surrenders in a chase of the same length
    Then the phone gets the lost-pursuit message without the too-short message
