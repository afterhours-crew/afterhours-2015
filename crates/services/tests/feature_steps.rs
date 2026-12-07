// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#[path = "../../../tools/specs/steps.rs"]
mod steps;

const OUTLINE: &str = r"@TST-OUT-001
Scenario Outline: Keep the selected value
  Given an empty selection
  When I select <value>
  Then I see <value>
  And I see <value>
  Examples:
    | value |
    | A\|B |
    | C |
  Examples:
    | value |
    | D |
";

#[test]
fn each_example_has_new_state_and_and_inherits_its_keyword() {
    let mut cases = Vec::new();
    steps::run(OUTLINE, "TST-OUT-001", String::new, |value, kind, step| {
        match kind {
            "Given" => assert!(value.is_empty()),
            "When" => {
                *value = step.strip_prefix("I select ").unwrap().to_owned();
                cases.push(value.clone());
            }
            "Then" => assert_eq!(step.strip_prefix("I see ").unwrap(), value),
            _ => return false,
        }
        true
    });
    assert_eq!(cases, ["A|B", "C", "D"]);
}

#[test]
#[should_panic(expected = "unbound step: Then I see A|B")]
fn a_missing_assertion_fails_the_scenario() {
    steps::run(OUTLINE, "TST-OUT-001", || (), |_, kind, _| kind != "Then");
}

#[test]
#[should_panic(expected = "no Examples column <missing>")]
fn a_missing_example_value_fails() {
    steps::run(
        &OUTLINE.replace("I see <value>", "I see <missing>"),
        "TST-OUT-001",
        || (),
        |_, _, _| true,
    );
}

const SCENARIO: &str = "@TST-GRD-001\nScenario: Act\nWhen I act\nThen it works";

fn exercise(source: &str) {
    steps::example(
        source,
        "TST-GRD-001",
        &["When I act", "Then it works"],
        || {},
    );
}

#[test]
fn descriptions_and_comments_do_not_add_steps() {
    exercise(&format!(
        "Feature: Actions\nDescribe ordinary use.\n# Background: historical note\n{SCENARIO}"
    ));
}

#[test]
fn unowned_instructions_and_unsupported_sections_fail_even_outside_the_selected_body() {
    for preamble in [
        "Background:\nGiven another account",
        "Given another account",
        "Rule: a special case",
        "Scenario Template: hidden",
        "Example: hidden",
        "Business Need: hidden",
        "Ability: hidden",
        "Scenarios:",
        "* prerequisite",
        "| setup |",
        "\"\"\"",
        "```",
        "Scenario: untagged",
        "@LOST-001\n# skipped",
    ] {
        let changed = format!("Feature: Actions\n{preamble}\n{SCENARIO}");
        assert!(
            std::panic::catch_unwind(|| exercise(&changed)).is_err(),
            "{preamble} passed"
        );
    }
    for ending in [
        "@ORPHAN-001",
        "@ORPHAN-001\nThen added guarantee",
        "Expect an unbound outcome",
        "@OTHER-001\nScenario: A second rule\nRule: changed",
    ] {
        let changed = format!("{SCENARIO}\n{ending}");
        assert!(
            std::panic::catch_unwind(|| exercise(&changed)).is_err(),
            "{ending} passed"
        );
    }
}
