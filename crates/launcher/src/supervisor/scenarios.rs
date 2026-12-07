// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#[path = "../../../../tools/specs/steps.rs"]
mod spec_steps;

fn supervisor_spec(feature: &str, id: &str) {
    spec_steps::run(
        feature,
        id,
        || (fake(), Action::Start, None),
        |(host, action, result), keyword, step| {
            match (keyword, step) {
                ("Given", "the launcher supervises a game started with its own local server") => {
                    *action = Action::Start;
                    host.polls.push_back(GamePoll::RoutingReady);
                }
                ("Given", "the launcher is hosting a server when it accepts a request to play") => {
                    *action = Action::Serve;
                    host.plays = [false, true].into();
                    host.polls.push_back(GamePoll::RoutingReady);
                    // End the fixture only after the joined game retires and hosting resumes.
                    host.stop_after_status = Some(5);
                }
                ("When", "the game process reports a normal exit") => {
                    host.game_exits_after_ready = Some(Some(0));
                    *result = Some(run(host, *action));
                }
                ("Then", "the launcher reports a finished session with exit code 0") => {
                    assert!(result.as_ref().unwrap().succeeded());
                    assert_eq!(host.states().last(), Some(&State::Finished));
                }
                (
                    "Then",
                    "the launcher completes shutdown of the server it started for that session",
                ) => {
                    assert!(!host.server_started);
                    let calls = host.names();
                    let stop = calls.iter().position(|&s| s == "stop_server").unwrap();
                    let finish = calls.iter().position(|&s| s == "status:finished").unwrap();
                    assert!(stop < finish);
                }
                (
                    "Then",
                    "the same session returns to ready and reports that its server is still running",
                ) => {
                    assert!(result.as_ref().unwrap().succeeded());
                    let (state, message) = &host.statuses[4];
                    assert_eq!(*state, State::Ready);
                    assert!(message.contains("The server is still running"));
                    let calls = host.names();
                    let stopping = calls.iter().position(|&s| s == "status:stopping").unwrap();
                    assert_eq!(
                        calls[..stopping]
                            .iter()
                            .filter(|&&s| s == "start_server")
                            .count(),
                        1
                    );
                    assert!(!calls[..stopping].contains(&"stop_server"));
                }
                (
                    "Given",
                    "the local server is running and the launcher is starting a game session",
                ) => {
                    host.server_started = true;
                    host.polls.push_back(GamePoll::NotReady);
                }
                (
                    "Given",
                    "the installation reports that its activation window is open during local startup",
                ) => {
                    host.server_started = true;
                    host.tick = Duration::from_secs(50);
                    host.polls = [
                        GamePoll::Activation,
                        GamePoll::Activation,
                        GamePoll::Activation,
                        GamePoll::NotReady,
                    ]
                    .into();
                }
                ("When", "the game reports its local connection is ready")
                | (
                    "When",
                    "the activation window closes and the game reports its local connection is ready",
                ) => {
                    host.polls.push_back(GamePoll::RoutingReady);
                    open_game(host).unwrap();
                }
                (
                    "Then",
                    "the launcher leaves activation, reports ready and tells the player when to continue",
                ) => {
                    assert_eq!(
                        host.states(),
                        [
                            State::Starting,
                            State::Activation,
                            State::Starting,
                            State::Ready
                        ]
                    );
                    assert!(host.statuses.last().unwrap().1.contains("press Space"));
                }
                (
                    "Then",
                    "the launcher completes local routing before reporting ready and prompting the player to press Space",
                ) => {
                    let calls = host.names();
                    let route = calls.iter().position(|&s| s == "apply_routing").unwrap();
                    let ready = calls.iter().position(|&s| s == "status:ready").unwrap();
                    assert!(route < ready);
                    assert!(
                        host.statuses
                            .first()
                            .unwrap()
                            .1
                            .contains("before pressing Space")
                    );
                    assert!(host.statuses.last().unwrap().1.contains("press Space"));
                }
                _ => return false,
            }
            true
        },
    );
}

// Executes: LCH-PRE-005
// Spec: LCH-PRE-005
#[test]
fn executes_lch_pre_005() {
    supervisor_spec(
        include_str!("../../../../specs/launcher/preflight-and-setup.feature"),
        "LCH-PRE-005",
    );
}

// Executes: LCH-RTE-001
// Spec: LCH-RTE-001
#[test]
fn executes_lch_rte_001() {
    supervisor_spec(
        include_str!("../../../../specs/launcher/routing-the-game.feature"),
        "LCH-RTE-001",
    );
}

// Executes: LCH-SES-001
// Spec: LCH-SES-001
#[test]
fn executes_lch_ses_001() {
    supervisor_spec(
        include_str!("../../../../specs/launcher/session-supervision.feature"),
        "LCH-SES-001",
    );
}

// Executes: LCH-SES-002
// Spec: LCH-SES-002
#[test]
fn executes_lch_ses_002() {
    supervisor_spec(
        include_str!("../../../../specs/launcher/session-supervision.feature"),
        "LCH-SES-002",
    );
}
