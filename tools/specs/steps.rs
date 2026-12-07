// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Test-only runner for the project's tagged Given/When/Then feature files.
// Each example starts with its own world. A binding returns false for an
// unsupported instruction; assertions inside a matched Then check the result.
use std::collections::BTreeMap;

fn cells(line: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut cell = String::new();
    let mut chars = line
        .strip_prefix('|')
        .expect("expected an Examples row")
        .chars();
    while let Some(c) = chars.next() {
        match c {
            '|' => result.push(std::mem::take(&mut cell).trim().to_owned()),
            '\\' => match chars.next().expect("dangling table escape") {
                'n' => cell.push('\n'),
                escaped @ ('|' | '\\') => cell.push(escaped),
                other => {
                    cell.push('\\');
                    cell.push(other);
                }
            },
            _ => cell.push(c),
        }
    }
    assert!(
        line.ends_with('|') && cell.is_empty() && !result.is_empty(),
        "bad Examples row: {line}"
    );
    result
}

fn expand(text: &str, values: &BTreeMap<String, String>) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('<') {
        result.push_str(before);
        let (key, tail) = after
            .split_once('>')
            .expect("unterminated example placeholder");
        result.push_str(
            values
                .get(key)
                .unwrap_or_else(|| panic!("no Examples column <{key}>")),
        );
        rest = tail;
    }
    result.push_str(rest);
    result
}

/// Bind a whole single-case integration fixture. All ordered steps must match
/// before calling the existing production regression, which also runs independently.
#[allow(dead_code)] // Not all crate test binaries use whole-case fixtures.
pub fn example(feature: &str, id: &str, expected: &[&str], exercise: impl FnOnce()) {
    let mut actual = Vec::new();
    run(
        feature,
        id,
        || (),
        |_, kind, step| {
            actual.push(format!("{kind} {step}"));
            true
        },
    );
    assert_eq!(
        actual, expected,
        "{id}: this fixture does not implement these steps"
    );
    exercise();
}

pub fn run<W>(
    feature: &str,
    id: &str,
    mut setup: impl FnMut() -> W,
    mut bind: impl FnMut(&mut W, &str, &str) -> bool,
) {
    let tag = format!("@{id}");
    let mut lines = feature.lines().enumerate().map(|(i, s)| (i + 1, s.trim()));
    // A selected tag must not discard shared setup or a surrounding rule.
    let mut previous_tag = false;
    let mut in_scenario = false;
    let mut matches = 0;
    for (number, line) in lines.clone() {
        let title = line
            .strip_prefix("Scenario:")
            .or_else(|| line.strip_prefix("Scenario Outline:"));
        assert_eq!(
            previous_tag,
            title.is_some(),
            "{id}:{number}: each tag must immediately precede its scenario"
        );
        previous_tag = line.starts_with('@');
        if previous_tag {
            assert!(
                line.len() > 1 && line.split_whitespace().count() == 1,
                "{id}:{number}: expected one scenario ID"
            );
            matches += usize::from(line == tag);
        }
        if let Some(title) = title {
            assert!(
                !title.trim().is_empty(),
                "{id}:{number}: empty scenario title"
            );
            in_scenario = true;
        }
        let section = line.split_once(':').map(|(name, _)| name);
        assert!(
            !matches!(
                section,
                Some(
                    "Background"
                        | "Rule"
                        | "Example"
                        | "Scenario Template"
                        | "Scenarios"
                        | "Business Need"
                        | "Ability"
                )
            ),
            "{id}:{number}: unsupported section {line}"
        );
        if !in_scenario {
            let keyword = line.split_whitespace().next().unwrap_or("");
            assert!(
                !matches!(keyword, "Given" | "When" | "Then" | "And" | "But" | "*")
                    && !["Examples:", "|", "\"\"\"", "```"]
                        .iter()
                        .any(|prefix| line.starts_with(prefix)),
                "{id}:{number}: instruction outside a tagged scenario: {line}"
            );
        }
    }
    assert!(!previous_tag, "{id}: tag without a scenario at end of file");
    assert_eq!(matches, 1, "expected exactly one {tag}");
    lines.by_ref().find(|(_, s)| *s == tag).unwrap();
    let (_, title) = lines.next().expect("scenario title after its ID");
    let outline = title.starts_with("Scenario Outline:");
    assert!(
        outline || title.starts_with("Scenario:"),
        "{id}: expected Scenario or Scenario Outline"
    );
    let mut steps = Vec::new();
    let mut kind = "";
    let mut examples = Vec::new();
    let mut in_table = false;
    let mut columns = Vec::new();
    let mut table_rows = 0;
    for (number, line) in lines.take_while(|(_, s)| !s.starts_with('@')) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with("Examples:") {
            assert!(
                outline && (!in_table || table_rows > 0),
                "{id}:{number}: unexpected or empty Examples table"
            );
            columns.clear();
            table_rows = 0;
            in_table = true;
        } else if in_table {
            let row = cells(line);
            if columns.is_empty() {
                assert!(
                    row.iter().all(|c| !c.is_empty()),
                    "{id}:{number}: empty column name"
                );
                columns = row;
            } else {
                assert_eq!(
                    row.len(),
                    columns.len(),
                    "{id}:{number}: wrong example width"
                );
                let fields: BTreeMap<_, _> = columns.iter().cloned().zip(row).collect();
                assert_eq!(
                    fields.len(),
                    columns.len(),
                    "{id}:{number}: duplicate example column"
                );
                examples.push(fields);
                table_rows += 1;
            }
        } else {
            let (keyword, text) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            kind = match keyword {
                "Given" | "When" | "Then" => keyword,
                "And" | "But" if !kind.is_empty() => kind,
                _ => panic!("{id}:{number}: unsupported step {line}"),
            };
            assert!(!text.trim().is_empty(), "{id}:{number}: empty step");
            steps.push((number, kind, text.trim()));
        }
    }
    for required in ["When", "Then"] {
        assert!(
            steps.iter().any(|(_, k, _)| *k == required),
            "{id}: missing {required}"
        );
    }
    if outline {
        assert!(table_rows > 0, "{id}: no examples to execute");
    } else {
        examples.push(BTreeMap::new());
    }
    for (index, values) in examples.iter().enumerate() {
        let mut world = setup();
        for &(number, keyword, text) in &steps {
            let text = if outline {
                expand(text, values)
            } else {
                text.to_owned()
            };
            println!("{id}:{number} (case {}): {keyword} {text}", index + 1);
            assert!(
                bind(&mut world, keyword, &text),
                "{id}:{number} (case {}): unbound step: {keyword} {text}",
                index + 1
            );
        }
    }
}
