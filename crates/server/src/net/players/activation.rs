// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
use super::*;

/// Longest wait for a held Alive (the event lane releases it after its
/// subscriptions, official E912 1.29 s).
const HELD_ALIVE_LIMIT_MS: u64 = 5_000;
/// Longest wait of a released participant's presentation for its world
/// memberships (official 0.2-2.1 s after Alive, E912 and E1026).
const PRESENTATION_LIMIT_MS: u64 = 3_000;

/// Whether a held Alive goes now: at once without an event lane (nothing
/// will subscribe the participant), after [`HELD_ALIVE_LIMIT_MS`] with one.
fn held_alive_due(lane: bool, held_ms: u64, now_ms: u64) -> bool {
    !lane || now_ms >= held_ms.saturating_add(HELD_ALIVE_LIMIT_MS)
}
/// Why a participant's free-roam presentation goes now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Release {
    /// Its Alive was not held.
    AtOnce,
    /// Its world memberships are out.
    Settled,
    /// [`PRESENTATION_LIMIT_MS`] passed first; `waited_ms` since Alive.
    Limit { waited_ms: u64 },
}

/// Whether a participant's free-roam presentation goes now, and why: at once
/// unless its Alive was held, then once its memberships are out or after
/// [`PRESENTATION_LIMIT_MS`].
fn presentation_release(released_ms: Option<u64>, settled: bool, now_ms: u64) -> Option<Release> {
    match released_ms {
        None => Some(Release::AtOnce),
        Some(_) if settled => Some(Release::Settled),
        Some(t) if now_ms >= t.saturating_add(PRESENTATION_LIMIT_MS) => Some(Release::Limit {
            waited_ms: now_ms - t,
        }),
        Some(_) => None,
    }
}

impl PlayerListener {
    /// A held Alive goes at once without an event lane, and after
    /// [`HELD_ALIVE_LIMIT_MS`] in any case.
    pub(super) fn release_held_alive(&mut self) {
        let lane = self.events.is_some() && !self.event_state.failed;
        let due: Vec<u16> = self
            .held_alive
            .iter()
            .filter(|(_, (_, held))| held_alive_due(lane, *held, self.world_ms))
            .map(|(&p, _)| p)
            .collect();
        for participant in due {
            if lane {
                tracing::warn!(
                    participant,
                    "held Alive released without the event subscriptions"
                );
            }
            let (rpc, _) = self.held_alive.remove(&participant).expect("listed");
            self.outbound.push_rpc(rpc);
            self.alive_released_ms.insert(participant, self.world_ms);
        }
    }
    /// A released participant presents once its world memberships are out
    /// (official E912: last membership 77.537 s, presentation 78.037 s), or
    /// after [`PRESENTATION_LIMIT_MS`]; any other entry presents at once.
    fn presentation_due(&self, participant: u16) -> Option<Release> {
        let released = self.alive_released_ms.get(&participant).copied();
        if released.is_none() {
            return Some(Release::AtOnce);
        }
        let world = self.players.objects();
        let settled = self.prologue.as_ref().is_none_or(|content| {
            self.world_volumes
                .settled(participant, &content.volumes, |site| {
                    world
                        .scene_endpoint(site.scene_key, site.serializer)
                        .is_some()
                })
        });
        presentation_release(released, settled, self.world_ms)
    }
    /// Membership follows the current owned lifecycle. Keep it behind all
    /// completion creations/binding refreshes and retain it under backpressure.
    pub(super) fn advance_world_activation(&mut self) -> Result<(), replication::Error> {
        if !self.pending_binding_refreshes.is_empty() {
            return Ok(());
        }
        // It follows the output queued when it was first due, not output
        // queued since: waiting for queues that later inflow refills held it
        // indefinitely (E1282). Plain motion and map snapshots are no barrier.
        let barrier = *self
            .activation_barrier
            .get_or_insert_with(|| self.outbound.barrier());
        if !self.outbound.passed(barrier) {
            return Ok(());
        }
        self.activation_barrier = None;
        self.release_held_alive();
        // Deactivation currently retires all configured volumes at return
        // start. Separate later sublevel retirement is not modeled here.
        let active: BTreeSet<_> = self.participants.in_free_roam().into_iter().collect();
        let targets: BTreeSet<_> = self
            .world_activation
            .as_ref()
            .into_iter()
            .flat_map(|a| a.participants())
            .chain(active.iter().copied())
            .collect();
        for participant in targets {
            // A held Alive keeps the whole activation for a later pass; the
            // world activation itself goes with Alive (official E912
            // 76.538 s), only the presentation waits for the memberships.
            if self.held_alive.contains_key(&participant) {
                continue;
            }
            // The garage volume subscription survives a crash. Only its
            // presentation is suspended until the driving context returns.
            let crashing = self.participants.stage(participant)
                == Some(nfs_world::participants::Stage::Crashing);
            // An in-world relocation (an event restart) keeps the world car,
            // so it keeps the garage-zone subscription too: the official host
            // neither clears nor assigns SpawnPoints again around a pause-menu
            // Restart (E994: one assignment at the garage exit, none through
            // the restart, the abandon and a repeat race). Clearing it here
            // left the client without the zone and its Enter Garage prompt
            // for the rest of the session (E1282).
            let relocating = self.participants.stage(participant)
                == Some(nfs_world::participants::Stage::Relocating);
            // The garage-zone notification stays hidden while either owns the car.
            let suspended = crashing || relocating;
            // Leaving free roam never revokes the garage-zone assignment: the
            // official host revokes it only in the frame that deletes the
            // world car at the garage entry (`garage_entry_revoke`), 7.4-7.7 s
            // after a drive-in's request, not at it (E1288; career 298.117 s,
            // E1285 2,355.126 s). Revoking here at the request ended it about
            // 7.9 s early (owned restart-007: 1,300.0 s against the car's
            // deletion at 1,307.9 s).
            let capacity =
                nfs_world::session::MAX_RPC_QUEUE.saturating_sub(self.outbound.rpcs.len());
            // Scripted intro driving shares world membership, but owns its
            // presentation through the authored story sequences. Its objects
            // are not the ordinary garage-exit presentation retained here.
            let release = (active.contains(&participant)
                && self.participants.intro_chapter(participant).is_none()
                && !self.free_roam_presented.contains(&participant))
            .then(|| self.presentation_due(participant))
            .flatten();
            let presenting = release.is_some();
            // AliveState and the driving context must have reached the client
            // before the garage-zone notification can trigger its prompt.
            // Prepare this on a clone so queue pressure retains the gate.
            let mut spawn_points = self.spawn_points.clone();
            let spawn_presence =
                if (presenting || suspended) && spawn_points.subscribed(participant) {
                    spawn_points.set_presentation_ready(participant, !suspended)?
                } else {
                    None
                };
            if presenting && self.free_roam_presented.len() >= MAX_WORLD_CARS {
                return Err(replication::Error::Bound);
            }
            let events = if presenting {
                Self::presentation_events(
                    self.logic.as_deref(),
                    crate::garage_logic::Which::FreeRoam,
                    &self.players,
                    &self.logic_ghosts,
                    self.persona,
                    participant,
                )?
            } else {
                Vec::new()
            };
            let presentation_count = events.len() + usize::from(spawn_presence.is_some());
            if presentation_count > capacity {
                break;
            }
            let replies = match self.world_activation.as_mut() {
                Some(activation) => activation.set(
                    participant,
                    active.contains(&participant),
                    capacity - presentation_count,
                    |id| {
                        self.players
                            .owns_participant(HOST_SELECTOR as u8, self.persona, id)
                    },
                )?,
                None => Vec::new(),
            };
            if self.world_activation.as_ref().is_some_and(|a| {
                a.participants().any(|id| id == participant) != active.contains(&participant)
            }) {
                // Activation could not reserve its complete output. Do not send
                // the presentation release or consume its once-only marker.
                continue;
            }
            if !replies.is_empty() {
                tracing::info!(
                    participant,
                    active = active.contains(&participant),
                    notifications = replies.len(),
                    "owned world participant activation queued"
                );
                self.outbound.extend_rpcs(
                    replies
                        .into_iter()
                        .map(nfs_world::participants::HostRpc::WorldActivation),
                );
                // A restarted participant's free-roam leave: the six keepers
                // follow its deactivation (E994: c2 m1, c47 m4, c19 m1, then
                // the keepers, 3/3).
                // A narrative accept's free-roam leave carries the same
                // refresh: in the accept frame (Manu 113.982 s r5578: s1 m1,
                // s45 m4, s18 m1, then the six keepers) or one frame after
                // the Alive leave (s1 m1 and s45 m4 at 380.800 s r18892; s18
                // m1, the six keepers and the volume leaves at 380.898 s
                // r18897).
                if !active.contains(&participant)
                    && ((relocating && self.event_state.restarting(participant))
                        || self.participants.in_narrative_movie(participant))
                {
                    self.queue_zero_refresh(participant);
                }
            }
            if presenting {
                // A release by the limit is an emergency path: the presentation
                // and its garage-zone flag answer went out before the world
                // memberships did (official 0.2-2.1 s, E912 and E1026).
                if let Some(Release::Limit { waited_ms }) = release {
                    tracing::warn!(
                        participant,
                        waited_ms,
                        limit_ms = PRESENTATION_LIMIT_MS,
                        producer = "world activation",
                        reason = "world memberships not settled",
                        "free-roam presentation released by its time limit"
                    );
                }
                self.outbound.extend_rpcs(events);
                self.free_roam_presented.insert(participant);
                self.alive_released_ms.remove(&participant);
            }
            if presenting || suspended {
                self.outbound.extend_rpcs(
                    spawn_presence.map(nfs_world::participants::HostRpc::SpawnOccupied),
                );
                self.spawn_points = spawn_points;
            }
        }
        self.free_roam_presented.retain(|p| active.contains(p));
        self.alive_released_ms.retain(|p, _| active.contains(p));
        Ok(())
    }
    /// The garage-entry revoke of `participant`'s garage-zone (SpawnPoints)
    /// assignment, for the output that deletes its world car: the official
    /// host revokes in that frame (career 298.117 s and 1,127.014 s, E1285
    /// 2,355.126 s, 99-187 ms after the entry sequence's deletion) and at no
    /// other time (E1288: 116 event game modes, a Restart, five abandons and
    /// fast travel in seven decodes; SpawnPoints SPEC rules 2 and 3).
    ///
    /// Guard: while the participant still has a world car (`world_cars`
    /// after the caller's removal) nothing is revoked and the attempt is
    /// logged with its `producer`. The revoke carries no occupied-flag
    /// change; the client's leave report owns the flag (no official revoke
    /// frame changes it). `None` without a live assignment.
    pub(super) fn garage_entry_revoke(
        spawn_points: &mut nfs_world::spawn_points::SpawnPoints,
        world_cars: &BTreeMap<u16, (u16, bool)>,
        participant: u16,
        producer: &'static str,
    ) -> Result<Option<nfs_world::participants::HostRpc>, replication::Error> {
        if spawn_points.bindings().is_none() || !spawn_points.subscribed(participant) {
            return Ok(None);
        }
        if let Some((&car, _)) = world_cars.iter().find(|(_, (p, _))| *p == participant) {
            tracing::warn!(
                participant,
                world_car = car,
                producer,
                "garage-zone revoke refused: the participant still has its world car; the assignment is kept until the garage entry deletes it"
            );
            return Ok(None);
        }
        let Some(revoked) = spawn_points.revoke(participant)? else {
            return Ok(None);
        };
        tracing::info!(
            participant,
            producer,
            flag_left_on = revoked.flag_left_on,
            "owned garage-zone assignment revoked with the world car's deletion"
        );
        Ok(Some(nfs_world::participants::HostRpc::Participant(
            revoked.notification,
        )))
    }
}

#[cfg(test)]
mod timing_tests {
    use super::*;
    use nfs_world::participants::{Call, Endpoint, HostRpc, Notification};

    #[test]
    fn a_held_alive_waits_for_the_event_lane_within_a_bound() {
        assert!(held_alive_due(false, 100, 100), "no lane: at once");
        assert!(!held_alive_due(true, 100, 100 + HELD_ALIVE_LIMIT_MS - 1));
        assert!(held_alive_due(true, 100, 100 + HELD_ALIVE_LIMIT_MS));
        let mut listener = PlayerListener::new(101);
        let alive = HostRpc::Participant(Notification {
            endpoint: Endpoint {
                scene: 2,
                selector: 1,
                serial: nfs_protocol::world::rpc::Serial::new(0).unwrap(),
            },
            participant: 7,
            call: Call::Enter,
        });
        listener.held_alive.insert(7, (alive, 40));
        listener.world_ms = 90;
        listener.release_held_alive();
        assert!(listener.held_alive.is_empty());
        assert_eq!(listener.outbound.rpcs.iter().collect::<Vec<_>>(), [&alive]);
        assert_eq!(listener.alive_released_ms.get(&7), Some(&90));
    }

    #[test]
    fn a_released_participant_presents_after_its_memberships_or_the_bound() {
        assert_eq!(
            presentation_release(None, false, 0),
            Some(Release::AtOnce),
            "not held: at once"
        );
        assert_eq!(presentation_release(Some(1_000), false, 1_000), None);
        assert_eq!(
            presentation_release(Some(1_000), true, 1_000),
            Some(Release::Settled)
        );
        assert_eq!(
            presentation_release(Some(1_000), false, 1_000 + PRESENTATION_LIMIT_MS - 1),
            None
        );
        assert_eq!(
            presentation_release(Some(1_000), false, 1_000 + PRESENTATION_LIMIT_MS),
            Some(Release::Limit {
                waited_ms: PRESENTATION_LIMIT_MS
            })
        );
        // Settling wins over the limit once both hold.
        assert_eq!(
            presentation_release(Some(1_000), true, 1_000 + 2 * PRESENTATION_LIMIT_MS),
            Some(Release::Settled)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nfs_protocol::world::rpc::Serial;
    use nfs_world::{
        bits::BitWriter,
        participants::{Bindings, Outcome},
        replication::sublevel::{Content, Kind, Profile, ordinary},
        world_activation::{Activation, Catalog, Site},
    };

    // Spec: GAR-ARR-001 (partly: the free-roam presentation follows arrival; rear camera, HUD and minimap display are observed live)
    #[test]
    fn activation_follows_complete_lifecycle_and_waits_for_presentation_and_capacity() {
        let mut startup = vec![Kind::RpcReferences; 117];
        startup[0] = Kind::Noop;
        let mut garage = vec![Kind::Rpc; 28];
        garage[0] = Kind::Noop;
        let profiles = Content::new(vec![
            (
                501,
                nfs_world::replication::sublevel::gameplay::profile().unwrap(),
            ),
            (502, Profile::new(false, &startup).unwrap()),
            (503, Profile::new(false, &garage).unwrap()),
            (
                504,
                Profile::new(false, &[Kind::Noop, Kind::Rpc, Kind::RpcBool]).unwrap(),
            ),
        ])
        .unwrap();
        let mut listener = PlayerListener::new(101);
        let creations = profiles
            .profiles()
            .enumerate()
            .map(|(i, (key, p))| {
                ordinary::creation(
                    (i + 1) as u16,
                    key,
                    None,
                    Serial::new(0).unwrap(),
                    &ordinary::unpopulated(p).unwrap(),
                    &profiles,
                )
                .unwrap()
            })
            .collect();
        let records = listener
            .players
            .create_scenes(&[1, 2, 3, 4], creations, &profiles)
            .unwrap();
        listener.spawn_points.bind(&records, 504).unwrap();
        listener.participants.bind(&records, 501, 502).unwrap();
        listener.participants.bind_exit(&records, 502, 503).unwrap();
        listener.participants.bind_return(&records, 502).unwrap();
        let site = |serializer| Site {
            scene_key: 501,
            serializer,
        };
        listener.world_activation = Some(
            Activation::bind(
                &records,
                &Catalog {
                    volumes: vec![site(5)],
                    presence: site(19),
                    streamed: site(47),
                    location: site(28),
                },
            )
            .unwrap(),
        );
        let player = listener
            .players
            .create(
                HOST_SELECTOR as u8,
                101,
                Request {
                    name: b"Driver".to_vec(),
                    flag: false,
                    slot: 0,
                },
            )
            .unwrap()
            .unwrap()
            .id;
        let participant = listener
            .players
            .join(HOST_SELECTOR as u8, 101, player)
            .unwrap()
            .unwrap()
            .id;
        let assign = listener.spawn_points.assign(participant, 1).unwrap();
        listener
            .spawn_points
            .set_presentation_ready(participant, false)
            .unwrap();
        let crossing = |method: u32| {
            let mut payload = BitWriter::new();
            payload
                .put(assign.endpoint.selector.into(), 9)
                .put(method.into(), 32)
                .put(1.0f64.to_bits(), 64)
                .put(1, 32)
                .align();
            let mut crossing = BitWriter::new();
            crossing
                .put(0, 32)
                .put(0, 32)
                .put(2, 8)
                .put(assign.endpoint.scene.into(), 13)
                .put(participant.into(), 13)
                .put(payload.bytes().len() as u64, 9)
                .put_span(payload.span());
            crossing
        };
        assert_eq!(
            listener
                .spawn_points
                .receive(crossing(nfs_world::spawn_points::REQUEST).span(), |_| true),
            Ok(Some(None))
        );
        let mut presentation = crate::garage_logic::tests::presentation_json();
        presentation["free_roam"]["events"][0]["target"] =
            serde_json::json!({"scene_content_key":501});
        listener.logic = Some(std::sync::Arc::new(
            crate::garage_logic::GarageLogic::from_json(&presentation).unwrap(),
        ));
        let bindings = Bindings::from_records(&records, 501, 502).unwrap().unwrap();
        let request = |endpoint: nfs_world::participants::Endpoint, method: u64| {
            let mut payload = BitWriter::new();
            payload
                .put(endpoint.selector.into(), 9)
                .put(method, 32)
                .align();
            let mut body = BitWriter::new();
            body.put(0, 32)
                .put(0, 32)
                .put(2, 8)
                .put(endpoint.scene.into(), 13)
                .put(participant.into(), 13)
                .put(payload.bytes().len() as u64, 9)
                .put_span(payload.span());
            body
        };
        listener.participants.begin(participant).unwrap();
        listener.participants.set_garage([None; 5]).unwrap();
        listener
            .participants
            .receive(request(bindings.inventory, 3).span(), |_| true)
            .unwrap();
        listener.participants.take_garage_bindings();
        listener.participants.finish_persistent(|_| true);
        assert!(listener.participants.begin_progression(participant));
        listener.participants.enter_garage_loading(participant);
        assert!(matches!(
            listener.participants.enter_customization(participant),
            Outcome::Advanced(_)
        ));
        listener.advance_world_activation().unwrap();
        assert!(listener.outbound.rpcs.is_empty());
        let exit = listener.participants.exit_bindings().unwrap();
        for (e, m) in [
            (exit.exit_request, 0),
            (exit.state_77, 3),
            (exit.ready_request, 0),
        ] {
            assert!(matches!(
                listener
                    .participants
                    .receive(request(e, m).span(), |_| true)
                    .unwrap(),
                Outcome::Advanced(_)
            ));
            listener.advance_world_activation().unwrap();
            assert!(listener.outbound.rpcs.is_empty());
        }
        assert!(matches!(
            listener.participants.arrived(participant),
            Outcome::Advanced(_)
        ));
        let section = Section {
            float_bits: None,
            flag: false,
            deleted: vec![],
            setup: None,
            records: vec![],
        };
        listener.outbound.push_entry((section.clone(), vec![]));
        listener.advance_world_activation().unwrap();
        assert!(listener.outbound.rpcs.is_empty());
        listener.outbound.entries.clear();
        listener.outbound.push_section(section);
        listener.advance_world_activation().unwrap();
        assert!(listener.outbound.rpcs.is_empty());
        listener.outbound.sections.clear();
        listener
            .pending_binding_refreshes
            .push_back((100, participant));
        listener.advance_world_activation().unwrap();
        assert!(listener.outbound.rpcs.is_empty());
        listener.pending_binding_refreshes.clear();
        let occupied =
            nfs_world::participants::HostRpc::Participant(nfs_world::participants::Notification {
                endpoint: exit.state_2,
                participant,
                call: nfs_world::participants::Call::Enter,
            });
        listener
            .outbound
            .resize_rpcs(nfs_world::session::MAX_RPC_QUEUE - 4, occupied);
        let before = listener.world_activation.clone();
        let before_spawn = listener.spawn_points.clone();
        listener.advance_world_activation().unwrap();
        assert_eq!(listener.world_activation, before);
        assert_eq!(listener.spawn_points, before_spawn);
        assert!(listener.free_roam_presented.is_empty());
        listener.outbound.rpcs.clear();
        listener.advance_world_activation().unwrap();
        assert_eq!(listener.outbound.rpcs.len(), 5);
        assert!(
            listener
                .outbound
                .rpcs
                .iter()
                .take(3)
                .all(|r| matches!(r, nfs_world::participants::HostRpc::WorldActivation(_)))
        );
        assert!(
            matches!(listener.outbound.rpcs.get(3),Some(nfs_world::participants::HostRpc::Event(e)) if e.event() == 17)
        );
        assert!(
            matches!(listener.outbound.rpcs.back(),Some(nfs_world::participants::HostRpc::SpawnOccupied(f)) if f.enabled)
        );
        listener.advance_world_activation().unwrap();
        assert_eq!(listener.outbound.rpcs.len(), 5);
        listener.outbound.rpcs.clear();
        listener.advance_world_activation().unwrap();
        assert!(listener.outbound.rpcs.is_empty());
        assert_eq!(
            listener
                .world_activation
                .as_ref()
                .unwrap()
                .participants()
                .collect::<Vec<_>>(),
            vec![participant]
        );
        // A crash temporarily removes the driving context, but is not a
        // garage return. Keep the volume subscription and token through three
        // recoveries, including occupancy changes while presentation is hidden.
        for _ in 0..3 {
            listener.participants.crashed(participant).unwrap();
            let before = listener.spawn_points.clone();
            listener.outbound.rpcs.clear();
            listener.outbound.resize_rpcs(
                nfs_world::session::MAX_RPC_QUEUE - 3,
                nfs_world::participants::HostRpc::Participant(assign),
            );
            listener.advance_world_activation().unwrap();
            assert_eq!(listener.spawn_points, before);
            listener.outbound.rpcs.clear();
            listener.advance_world_activation().unwrap();
            assert_eq!(listener.spawn_points.assigned(participant), Some(1));
            assert!(!listener.outbound.rpcs.iter().any(|r| matches!(
                r, nfs_world::participants::HostRpc::Participant(n)
                    if n.call == nfs_world::participants::Call::Leave
            )));
            assert!(matches!(
                listener.outbound.rpcs.back(),
                Some(nfs_world::participants::HostRpc::SpawnOccupied(f)) if !f.enabled
            ));
            listener.outbound.rpcs.clear();
            // Repeated callbacks are still accepted under the same token;
            // their notification remains hidden until driving is restored.
            for method in [
                nfs_world::spawn_points::RELEASE,
                nfs_world::spawn_points::REQUEST,
            ] {
                assert_eq!(
                    listener
                        .spawn_points
                        .receive(crossing(method).span(), |_| true),
                    Ok(Some(None))
                );
            }
            listener.participants.recovered(participant).unwrap();
            listener.advance_world_activation().unwrap();
            assert!(matches!(
                listener.outbound.rpcs.back(),
                Some(nfs_world::participants::HostRpc::SpawnOccupied(f)) if f.enabled
            ));
            listener.outbound.rpcs.clear();
        }
        let returning = nfs_world::participants::ReturnBindings::from_records(&records, 502)
            .unwrap()
            .unwrap();
        for _ in 0..2 {
            assert!(matches!(
                listener
                    .participants
                    .receive(request(returning.request, 0).span(), |_| true),
                Ok(Outcome::Advanced(_))
            ));
        }
        // The confirmed return leaves free roam (the world deactivation goes)
        // but keeps the garage-zone assignment: its revoke waits for the
        // world car's deletion at the end of the entry sequence (E1288,
        // career 298.117 s; it went at the request before).
        listener.advance_world_activation().unwrap();
        assert!(
            listener
                .outbound
                .rpcs
                .iter()
                .any(|r| matches!(r, nfs_world::participants::HostRpc::WorldActivation(_)))
        );
        assert!(!listener.outbound.rpcs.iter().any(|r| matches!(
            r,
            nfs_world::participants::HostRpc::Participant(n) if n.endpoint == assign.endpoint
        ) || matches!(
            r,
            nfs_world::participants::HostRpc::SpawnOccupied(_)
        )));
        assert!(listener.spawn_points.subscribed(participant));
        listener.outbound.rpcs.clear();
        listener.advance_world_activation().unwrap();
        assert!(listener.outbound.rpcs.is_empty());
    }

    /// The setup of the test above up to the participant's arrival in free
    /// roam, for tests that start there.
    fn arrived_in_free_roam() -> PlayerListener {
        let mut startup = vec![Kind::RpcReferences; 117];
        startup[0] = Kind::Noop;
        let mut garage = vec![Kind::Rpc; 28];
        garage[0] = Kind::Noop;
        let profiles = Content::new(vec![
            (
                501,
                nfs_world::replication::sublevel::gameplay::profile().unwrap(),
            ),
            (502, Profile::new(false, &startup).unwrap()),
            (503, Profile::new(false, &garage).unwrap()),
            (
                504,
                Profile::new(false, &[Kind::Noop, Kind::Rpc, Kind::RpcBool]).unwrap(),
            ),
        ])
        .unwrap();
        let mut listener = PlayerListener::new(101);
        let creations = profiles
            .profiles()
            .enumerate()
            .map(|(i, (key, p))| {
                ordinary::creation(
                    (i + 1) as u16,
                    key,
                    None,
                    Serial::new(0).unwrap(),
                    &ordinary::unpopulated(p).unwrap(),
                    &profiles,
                )
                .unwrap()
            })
            .collect();
        let records = listener
            .players
            .create_scenes(&[1, 2, 3, 4], creations, &profiles)
            .unwrap();
        listener.spawn_points.bind(&records, 504).unwrap();
        listener.participants.bind(&records, 501, 502).unwrap();
        listener.participants.bind_exit(&records, 502, 503).unwrap();
        listener.participants.bind_return(&records, 502).unwrap();
        let site = |serializer| Site {
            scene_key: 501,
            serializer,
        };
        listener.world_activation = Some(
            Activation::bind(
                &records,
                &Catalog {
                    volumes: vec![site(5)],
                    presence: site(19),
                    streamed: site(47),
                    location: site(28),
                },
            )
            .unwrap(),
        );
        let player = listener
            .players
            .create(
                HOST_SELECTOR as u8,
                101,
                Request {
                    name: b"Driver".to_vec(),
                    flag: false,
                    slot: 0,
                },
            )
            .unwrap()
            .unwrap()
            .id;
        let participant = listener
            .players
            .join(HOST_SELECTOR as u8, 101, player)
            .unwrap()
            .unwrap()
            .id;
        let assign = listener.spawn_points.assign(participant, 1).unwrap();
        listener
            .spawn_points
            .set_presentation_ready(participant, false)
            .unwrap();
        let crossing = |method: u32| {
            let mut payload = BitWriter::new();
            payload
                .put(assign.endpoint.selector.into(), 9)
                .put(method.into(), 32)
                .put(1.0f64.to_bits(), 64)
                .put(1, 32)
                .align();
            let mut crossing = BitWriter::new();
            crossing
                .put(0, 32)
                .put(0, 32)
                .put(2, 8)
                .put(assign.endpoint.scene.into(), 13)
                .put(participant.into(), 13)
                .put(payload.bytes().len() as u64, 9)
                .put_span(payload.span());
            crossing
        };
        assert_eq!(
            listener
                .spawn_points
                .receive(crossing(nfs_world::spawn_points::REQUEST).span(), |_| true),
            Ok(Some(None))
        );
        let mut presentation = crate::garage_logic::tests::presentation_json();
        presentation["free_roam"]["events"][0]["target"] =
            serde_json::json!({"scene_content_key":501});
        listener.logic = Some(std::sync::Arc::new(
            crate::garage_logic::GarageLogic::from_json(&presentation).unwrap(),
        ));
        let bindings = Bindings::from_records(&records, 501, 502).unwrap().unwrap();
        let request = |endpoint: nfs_world::participants::Endpoint, method: u64| {
            let mut payload = BitWriter::new();
            payload
                .put(endpoint.selector.into(), 9)
                .put(method, 32)
                .align();
            let mut body = BitWriter::new();
            body.put(0, 32)
                .put(0, 32)
                .put(2, 8)
                .put(endpoint.scene.into(), 13)
                .put(participant.into(), 13)
                .put(payload.bytes().len() as u64, 9)
                .put_span(payload.span());
            body
        };
        listener.participants.begin(participant).unwrap();
        listener.participants.set_garage([None; 5]).unwrap();
        listener
            .participants
            .receive(request(bindings.inventory, 3).span(), |_| true)
            .unwrap();
        listener.participants.take_garage_bindings();
        listener.participants.finish_persistent(|_| true);
        assert!(listener.participants.begin_progression(participant));
        listener.participants.enter_garage_loading(participant);
        assert!(matches!(
            listener.participants.enter_customization(participant),
            Outcome::Advanced(_)
        ));
        listener.advance_world_activation().unwrap();
        assert!(listener.outbound.rpcs.is_empty());
        let exit = listener.participants.exit_bindings().unwrap();
        for (e, m) in [
            (exit.exit_request, 0),
            (exit.state_77, 3),
            (exit.ready_request, 0),
        ] {
            assert!(matches!(
                listener
                    .participants
                    .receive(request(e, m).span(), |_| true)
                    .unwrap(),
                Outcome::Advanced(_)
            ));
            listener.advance_world_activation().unwrap();
            assert!(listener.outbound.rpcs.is_empty());
        }
        assert!(matches!(
            listener.participants.arrived(participant),
            Outcome::Advanced(_)
        ));
        listener
    }

    #[test]
    fn activation_proceeds_after_its_barrier_under_continuous_lifecycle_inflow() {
        let mut listener = arrived_in_free_roam();
        // Unrelated lifecycle output fills the section queue, more keeps
        // arriving every pass, and the session takes one item per 50 ms pass.
        let noise = Section {
            float_bits: None,
            flag: false,
            deleted: vec![9],
            setup: None,
            records: vec![],
        };
        listener
            .outbound
            .resize_sections(MAX_PENDING - 1, noise.clone());
        let mut passes = 0;
        loop {
            listener.advance_world_activation().unwrap();
            if listener
                .outbound
                .rpcs
                .iter()
                .any(|r| matches!(r, nfs_world::participants::HostRpc::WorldActivation(_)))
            {
                break;
            }
            passes += 1;
            assert!(
                passes <= MAX_PENDING + 1,
                "activation still held after {passes} passes of 50 ms"
            );
            // One flush pass: the session takes the oldest item; new inflow
            // belongs to the next pass.
            listener.outbound.pop_lane();
            listener.outbound.seal();
            listener.outbound.push_section(noise.clone());
        }
        assert!(passes >= MAX_PENDING - 1, "it followed the earlier output");
        assert!(
            !listener.outbound.sections.is_empty(),
            "later inflow still waits"
        );
    }

    /// A narrative accept's free-roam leave queues the six keepers' zero
    /// refresh after its world deactivation, as a restart's leave does
    /// (Manu 113.982 s r5578 and 380.898 s r18897: s18 m1, then the six
    /// keepers); an ordinary leave of free roam (here the crash) does not.
    #[test]
    fn a_narrative_leave_of_free_roam_queues_the_keepers_zero_refresh() {
        let leave = |narrative: bool| {
            let mut listener = arrived_in_free_roam();
            let participant = listener.players.player_participants().next().unwrap();
            let records = listener.players.objects().snapshot();
            assert!(listener.participants.bind_intro(&records, 502).unwrap());
            listener.scoring = Some(std::sync::Arc::new(crate::scoring::tests::content()));
            // The arrival's activation, then the leave.
            listener.advance_world_activation().unwrap();
            listener.outbound.rpcs.clear();
            let intro = listener.participants.intro_bindings().unwrap().opening;
            if narrative {
                let left = listener
                    .participants
                    .narrative_movie_begin(participant, intro);
                assert!(matches!(left, Outcome::Advanced(_)), "{left:?}");
            } else {
                listener.participants.crashed(participant).unwrap();
            }
            listener.advance_world_activation().unwrap();
            let deactivated = listener
                .outbound
                .rpcs
                .iter()
                .any(|r| matches!(r, nfs_world::participants::HostRpc::WorldActivation(_)));
            (
                participant,
                listener.scoring_state.zero_banks.clone(),
                deactivated,
            )
        };
        let (participant, banks, deactivated) = leave(true);
        assert!(deactivated, "the world deactivation is queued");
        assert_eq!(
            banks,
            [crate::net::players::scoring::ZeroBank {
                participant,
                after: 0
            }]
        );
        assert!(leave(false).1.is_empty());
    }

    const LIMIT_RELEASE: &str = "free-roam presentation released by its time limit";

    /// Whether the free-roam presentation (event 17) went out.
    fn presented(listener: &PlayerListener) -> bool {
        listener
            .outbound
            .rpcs
            .iter()
            .any(|r| matches!(r, nfs_world::participants::HostRpc::Event(e) if e.event() == 17))
    }

    /// A presentation whose memberships are out goes without a warning; one
    /// released by [`PRESENTATION_LIMIT_MS`] logs it once, with the same
    /// output as before.
    #[test]
    fn a_presentation_released_by_its_limit_is_logged_and_a_settled_one_is_not() {
        let mut listener = arrived_in_free_roam();
        let participant = listener.players.player_participants().next().unwrap();
        // No prologue content: no memberships to wait for.
        listener.alive_released_ms.insert(participant, 1_000);
        listener.world_ms = 1_100;
        let ((), settled) = crate::net::players::test_wire::warnings(|| {
            listener.advance_world_activation().unwrap();
        });
        assert!(presented(&listener));
        assert!(!settled.contains(LIMIT_RELEASE), "{settled}");

        let mut listener = arrived_in_free_roam();
        // Prologue content whose memberships were never published.
        listener.prologue = crate::net::players::prologue::tests::setup()
            .0
            .prologue
            .clone();
        assert!(listener.prologue.is_some());
        listener.alive_released_ms.insert(participant, 1_000);
        let ((), log) = crate::net::players::test_wire::warnings(|| {
            listener.world_ms = 1_000 + PRESENTATION_LIMIT_MS - 1;
            listener.advance_world_activation().unwrap();
            assert!(!presented(&listener));
            listener.outbound.rpcs.clear();
            listener.world_ms = 1_000 + PRESENTATION_LIMIT_MS;
            listener.advance_world_activation().unwrap();
            assert!(presented(&listener));
            assert!(
                matches!(listener.outbound.rpcs.back(), Some(nfs_world::participants::HostRpc::SpawnOccupied(f)) if f.enabled)
            );
            listener.outbound.rpcs.clear();
            listener.world_ms += 1_000;
            listener.advance_world_activation().unwrap();
            assert!(!presented(&listener), "once");
        });
        assert_eq!(log.matches(LIMIT_RELEASE).count(), 1, "{log}");
        assert!(
            log.contains(&format!("waited_ms={PRESENTATION_LIMIT_MS}")),
            "{log}"
        );
    }
}
