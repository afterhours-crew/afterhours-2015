// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

pub(super) const FEATURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../specs/police/losing-and-regaining-sight.feature"
));

// Executes: PUR-COOL-FIRST-001
// Spec: PUR-COOL-FIRST-001
#[test]
fn executes_pur_cool_first_001() {
    crate::feature_steps::run(
        FEATURE,
        "PUR-COOL-FIRST-001",
        || (start(401, 9, range(0, 4), &[], None).0, Frame::default()),
        |(session, frame), kind, step| {
            match (kind, step) {
                ("Given", "police have asked a driver with no outstanding fines to pull over") => {
                    session.set_spot_geometry(0.0, BTreeMap::from([(9, 10.0)]));
                    session.set_walk_inputs(WalkInputs {
                        prompt: Some((Some(0.0), crate::pursuit::tests::prompt_rules())),
                        bust: None,
                    });
                    session
                        .frame_walks(1.0 / 30.0, &[1.0 / 30.0], &vis(&[(0.0, false, 9)]))
                        .unwrap();
                    assert_eq!(session.surrender_prompt, Some(true));
                    assert_eq!(session.pursuit().total_fine(), 0);
                }
                ("When", "the driver enters cooldown before surrendering") => {
                    let walks: Vec<_> = (2..=272).map(|w| f64::from(w) / 30.0).collect();
                    *frame = session.frame_walks(272.0 / 30.0, &walks, &[]).unwrap();
                    assert_eq!(session.state(), State::Cooldown);
                    assert_eq!(session.pursuit().activated(), None);
                }
                ("Then", "the pull-over prompt closes") => {
                    for field in [9, 10] {
                        assert!(frame.carriers.contains(&(
                            272.0 / 30.0,
                            Carrier::Bool {
                                field,
                                value: false
                            }
                        )));
                    }
                    assert_eq!(session.surrender_prompt, None);
                }
                ("When", "police spot the driver again") => {
                    let at = 273.0 / 30.0;
                    let report = ClientInput::Visibility {
                        method: 4,
                        participant: 9,
                    };
                    *frame = session
                        .tick_walks(at, &[at], &[(at, report)], &[], &mut |_, _| true)
                        .unwrap();
                    assert!(frame.inputs.iter().all(Result::is_ok));
                }
                ("Then", "the chase starts immediately") => {
                    assert_eq!(session.state(), State::Active);
                    assert_eq!(session.pursuit().activated(), Some(273.0 / 30.0));
                    assert!(
                        frame
                            .carriers
                            .contains(&(273.0 / 30.0, logic(Ghost::Mode, 2, &[36])))
                    );
                }
                (
                    "Then",
                    "police charge $100 for spotting the driver and $400 for ignoring the pull-over request",
                ) => {
                    let fines: Vec<_> = frame
                        .carriers
                        .iter()
                        .filter_map(|(_, carrier)| match carrier {
                            Carrier::Fine { action, amount } => Some((*action, *amount)),
                            _ => None,
                        })
                        .collect();
                    assert_eq!(
                        fines,
                        [
                            (Action::Spotted as u8, 100),
                            (Action::IgnoredSurrender as u8, 400)
                        ]
                    );
                    assert_eq!(session.pursuit().total_fine(), 500);
                }
                _ => return false,
            }
            true
        },
    );
}
