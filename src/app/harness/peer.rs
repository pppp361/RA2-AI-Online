//! The agent's network seat in a human-started local Skirmish.
//! No lobby discovery, relay, render window or model-side clock.

use std::net::{Ipv4Addr, SocketAddrV4};

use anyhow::{Context, Result, bail, ensure};

use crate::app::external_launch::ExternalMatchResult;
use crate::app::frontend::cncnet_spawn::DirectSpawn;
use crate::app::lan_service::{self, LanService, SetupKeepalive};
use crate::app::match_bootstrap::LoadingStartup;
use crate::app::match_runtime::{
    NetworkFrame,
    beacons::BeaconManager,
    frame_pacer::{self, LocalFramePacer},
    network_match::{self, ConnectionError},
    session::MatchSession,
    sim_host::SimHost,
    sim_tick::{self, FrameResume},
};
use crate::app::process_assets::ProcessAssets;
use crate::assets::asset_manager::MediaArchiveMode;
use crate::net::lan_messages::{LanMessage, LanMessageKind, ingame::BeaconMessage};
use crate::net::live_commands::LiveCommandSession;
use crate::net::reliable::LAN_PRODUCT_ID;
use crate::sim::command::CommandEnvelope;
use crate::sim::production::{ProductionCategory, ProductionFactoryVisit};
use crate::sim::runtime::SimRuntime;
use crate::sim::scenario_bootstrap::{MatchLaunchDescriptor, MatchNetworkStart};
use crate::sim::world::{FrameEffects, LifecycleOutput, TickLane};
use crate::util::config::GameConfig;

#[derive(PartialEq, Eq)]
enum Phase {
    WaitingForHost,
    HostReady,
    AwaitingAck,
    Playing,
    Leaving(ExternalMatchResult),
}

pub(super) enum Step {
    Waiting,
    Committed,
    Finished(ExternalMatchResult),
}

pub(super) struct Peer {
    phase: Phase,
    max_orders: usize,
    cooldown_ticks: u32,
    full_map: bool,
    players: super::briefing::Roster,
    desktop: SocketAddrV4,
    config: GameConfig,
    assets: ProcessAssets,
    session: MatchSession,
    service: Option<LanService>,
    live: Option<LiveCommandSession>,
    inbox: super::messages::Inbox,
    own_beacons: BeaconManager,
    host: SimHost,
}

fn desktop_endpoint(direct: &DirectSpawn) -> Result<SocketAddrV4> {
    let Some(Some(host)) = direct.peers.first() else {
        bail!("missing the desktop at source 0");
    };
    // DirectAdmission checks that the single empty endpoint belongs to
    // this participant. All peers, including the other guests, stay local.
    let mut ports = std::collections::BTreeSet::from([direct.local_port]);
    ensure!(
        (2..=super::lobby::MAX_PARTICIPANTS).contains(&direct.peers.len())
            && direct.local_port != 0
            && direct.peers.iter().flatten().all(|peer| {
                *peer.ip() == Ipv4Addr::LOCALHOST && peer.port() != 0 && ports.insert(peer.port())
            })
            && ports.len() == direct.peers.len(),
        "direct play needs a valid roster with distinct loopback ports for the desktop and each model"
    );
    Ok(*host)
}

impl Peer {
    pub(super) fn player_settings(&self) -> (usize, u32, bool) {
        (self.max_orders, self.cooldown_ticks, self.full_map)
    }

    pub(super) fn open() -> Result<Self> {
        let config = GameConfig::load()?;
        let launch = super::lobby::Launch::guest()?;
        let direct = launch.guest_transport();
        let desktop = desktop_endpoint(&direct)?;
        let mut assets = ProcessAssets::new(MediaArchiveMode::STOCK_DIGITAL, true);
        let mut manager = assets.reconstruct_manager(&config.paths.ra2_dir)?;
        manager.open_for_play();
        assets
            .initialize_sources_if_needed(&manager)
            .map_err(anyhow::Error::msg)?;
        manager.register_neutral_archives()?;
        let modes = crate::skirmish_modes::skirmish_modes_from_assets(&manager)
            .map_err(|error| anyhow::anyhow!("read game modes: {error}"))?;
        assets.install_native_ini_hashes(&manager, &modes);
        assets.return_from_loading(manager);
        // begin_direct_spawn computes the same agreement as the host and
        // installs this session's shared rules before hashing them.
        let mut session = MatchSession::default();
        let service = crate::app::lan_service_driver::begin_direct_spawn(
            Some(&config),
            None,
            &mut None,
            &Default::default(),
            &mut session,
            &mut assets,
            launch.session,
            direct,
            launch.seed,
        )?
        .with_team_beacons();
        ensure!(!session.host(), "guest cannot own the host clock");
        eprintln!("Guest admitted, waiting for desktop GO from {desktop}");
        Ok(Self {
            phase: Phase::WaitingForHost,
            max_orders: launch.max_orders,
            cooldown_ticks: launch.cooldown_ticks,
            full_map: launch.full_map,
            players: Default::default(),
            config,
            assets,
            desktop,
            session,
            service: Some(service),
            live: None,
            inbox: Default::default(),
            own_beacons: Default::default(),
            host: SimHost::new(crate::headless_scenario::sim_drivers()),
        })
    }

    pub(super) fn take_players(&mut self) -> super::briefing::Roster {
        std::mem::take(&mut self.players)
    }

    pub(super) fn runtime(&mut self) -> Result<&mut SimRuntime> {
        self.host
            .tick_parts()
            .map(|(rt, _)| rt)
            .context("no live guest world")
    }

    // The desktop drives GO. Do not advance until our ready packet was
    // acknowledged. The same service and socket then become the live session.
    fn setup(&mut self, now: u32, ok: bool) -> Result<()> {
        let service = self.service.as_mut().context("missing setup transport")?;
        let launch = self.session.network_setup().context("lost guest roster")?;
        lan_service::announce(
            Some(service),
            None,
            &self.session,
            || launch.local_player().clone(),
            true,
            true,
            now,
        );
        while let Some(incoming) = service.pop_global_received() {
            if incoming.product_id != LAN_PRODUCT_ID {
                continue;
            }
            let Some(source) = self.session.network_endpoint_source(incoming.source) else {
                continue;
            };
            let Ok(message) = LanMessage::decode(&incoming.payload) else {
                continue;
            };
            match message.kind() {
                LanMessageKind::Keepalive if incoming.source == self.desktop => {
                    match service.accept_setup_keepalive(&self.session, &incoming, &message, now)? {
                        SetupKeepalive::OtherBuild(_) => bail!("desktop and guest builds differ"),
                        SetupKeepalive::OtherRules(_) => bail!("desktop and guest rules differ"),
                        _ => {}
                    }
                }
                LanMessageKind::Go
                    if incoming.source == self.desktop && self.phase == Phase::WaitingForHost =>
                {
                    lan_service::ensure_host_source(Some(service), &self.session, incoming.source)?;
                    let Some(proof) = message.session_proof()? else {
                        continue;
                    };
                    if service.validate_peer_agreement(&proof)
                        && service.peer_admission_matches(incoming.source, &proof)
                        && service.setup_maps_verified(None)
                        && service.setup_roster_complete(&self.session)
                    {
                        eprintln!("Desktop GO accepted");
                        self.phase = Phase::HostReady;
                    }
                }
                LanMessageKind::Departure => {
                    // Before freeze there is no live connection list yet.
                    if let Some(proof) = message.session_proof()?
                        && service.validate_scope(&proof)
                        && service.peer_admission_matches(incoming.source, &proof)
                    {
                        bail!(
                            "{} left during setup",
                            network_match::participant_name(&self.session, source)
                        );
                    }
                }
                _ => {}
            }
        }
        if self.phase == Phase::HostReady && service.can_queue_go(1) {
            let actual = crate::app::shell_network_setup::agreement::local(
                &crate::app::network_build_version(),
                Some(&self.config),
                &self.session,
                &mut self.assets,
            )?;
            ensure!(
                service.setup_agreement() == Some(&actual),
                "guest setup changed before GO"
            );
            service.apply_start_timing(false, false);
            if service.queue_go(
                &LanMessage::ready_to_go(),
                &[lan_service::direct(self.desktop)],
            )? {
                self.phase = Phase::AwaitingAck;
            }
        }
        if self.phase == Phase::AwaitingAck {
            let observed = service
                .go_transport_observation(ok)
                .context("lost GO transport")?;
            ensure!(observed.service_ok, "failed to deliver guest ready");
            if observed.queued == 0 {
                service.apply_start_timing(false, true);
                self.session
                    .prepare_network_timing(2, || observed.response_time)?;
                self.load()?;
            }
        }
        Ok(())
    }

    fn loading_progress(&mut self, percent: i32) -> Result<()> {
        lan_service::LoadingNetworkService::borrow(&mut self.session, self.service.as_mut(), false)?
            .context("desktop disconnected during loading")?
            .milestone(percent, |_, _, _| {})
    }

    fn load(&mut self) -> Result<()> {
        let seed = self
            .session
            .network_start_seed()
            .context("missing admitted seed")?;
        let startup = self.session.freeze_network_start(seed, None)?;
        eprintln!("Guest ready acknowledged, loading map");
        let LoadingStartup::Network(prepared) = &startup else {
            bail!("missing network start")
        };
        self.loading_progress(1)?;
        let mut launch = MatchLaunchDescriptor::from_resolved(prepared.launch_session().clone())
            .map_err(anyhow::Error::msg)?
            .with_rule_policy(startup.match_spec().rules());
        let wol = prepared.wol_start();
        launch.set_network_start(MatchNetworkStart {
            max_ahead_frames: Some(prepared.max_ahead_frames()),
            tournament: wol.tournament,
            squad_lists: wol.squad_lists.clone(),
        });
        let path = std::path::absolute("spawnmap.ini")?;
        let loaded = crate::headless_scenario::load_with_launch_and_ini(
            &self.config.paths.ra2_dir,
            path.to_str().context("non-UTF-8 map path")?,
            seed,
            launch,
            &self.config.ini,
            startup.session_mode(),
            prepared.native_id_prefix(),
            self.assets.native_rules_mut_with_tile_cache().0,
        )
        .map_err(anyhow::Error::msg)?;
        let expected = prepared
            .local_map_source()
            .and_then(|source| source.physical_identity())
            .context("no admitted map identity")?;
        ensure!(
            loaded.source.physical_identity() == Some(expected),
            "map changed during loading"
        );
        let mut rt = loaded.runtime;
        self.players = super::briefing::players(&rt, prepared.launch_session(), self.full_map);
        // Shared desktop batching, animation and turn-stream policies. This
        // only configures the world. No replay clock or recorded inputs.
        rt.simulation.prepare_authored_replay_world();
        rt.simulation
            .hash_state_every(sim_tick::play_hash_interval(true));
        self.loading_progress(100)?;
        self.session
            .hand_mode_to_world(rt.simulation.session().game_mode());
        self.host.install(Some(rt));
        lan_service::install_gameplay(
            false,
            Some(&self.config),
            &mut self.service,
            &mut self.live,
            &self.session,
            &mut self.host,
            &mut self.assets,
        )?;
        ensure!(self.live.is_some(), "no live LAN command session");
        eprintln!("Waiting for the initial lockstep frame");
        self.phase = Phase::Playing;
        Ok(())
    }

    pub(super) fn take_messages(&mut self, step: &Step) -> Option<serde_json::Value> {
        if self.phase != Phase::Playing {
            return None;
        }
        self.inbox
            .take_update(&self.session, &self.host, !matches!(step, Step::Waiting))
    }

    pub(super) fn send_message(
        &mut self,
        request: super::messages::MessageRequest,
    ) -> Result<serde_json::Value, String> {
        let reply = request.queue(&mut self.session, &self.host, &mut self.own_beacons)?;
        lan_service::drain_match_requests(
            self.service.as_mut(),
            self.live.as_mut(),
            &mut self.session,
            &self.host,
            || "Harness".to_owned(),
        );
        Ok(reply)
    }

    // Same sequence as confirmed surrender (Abort 0x0048CA34, 0x0048CAA1).
    // EXIT alone can hand an undefeated House to the computer. Admit both
    // records together so a full FIFO retries without a duplicate DESTRUCT.
    fn queue_exit(&mut self, outcome: ExternalMatchResult) -> Result<()> {
        let sim = &mut self.runtime()?.simulation;
        let owner = sim.session().current_house().context("no guest house")?;
        let tick = sim.session().tick();
        let mut commands = Vec::with_capacity(2);
        if outcome == ExternalMatchResult::Quit {
            let destruct = sim
                .encode_destruct_record(owner)
                .context("cannot encode DESTRUCT")?;
            commands.push(CommandEnvelope::synchronized(destruct, tick));
        }
        let exit = sim
            .encode_exit_record(owner)
            .context("cannot encode EXIT")?;
        commands.push(CommandEnvelope::synchronized(exit, tick));
        if sim.issue_local_commands(commands) {
            self.live
                .as_mut()
                .context("lost live transport")?
                .keep_running_for_exit();
            self.phase = Phase::Leaving(outcome);
        }
        Ok(())
    }

    pub(super) fn advance(&mut self, pacer: &mut LocalFramePacer, resign: bool) -> Result<Step> {
        let now = frame_pacer::wall_clock_bucket();
        let ok = lan_service::service_transport(
            true,
            self.service.as_mut(),
            self.live.as_mut(),
            &mut self.host,
            now,
        );
        if !matches!(self.phase, Phase::Playing | Phase::Leaving(_)) {
            self.setup(now, ok)?;
            return Ok(Step::Waiting);
        }
        if resign && self.phase == Phase::Playing {
            self.queue_exit(ExternalMatchResult::Quit)?;
        }
        let service = self.service.as_ref().context("LAN service closed")?;
        let live = self.live.as_mut().context("lost live transport")?;
        while let Some(incoming) = live.pop_global_received() {
            if incoming.product_id != LAN_PRODUCT_ID {
                continue;
            }
            let Some(source) = self
                .session
                .network_endpoint_source(incoming.source)
                .filter(|source| {
                    self.session
                        .network_connected_source_indices()
                        .contains(source)
                })
            else {
                continue;
            };
            if let Ok(beacon) = BeaconMessage::decode(&incoming.payload) {
                self.inbox.beacon(&self.session, &self.host, source, beacon);
                continue;
            }
            let Ok(message) = LanMessage::decode(&incoming.payload) else {
                continue;
            };
            if let Some(chat) = message.in_game_chat_fields() {
                self.inbox.chat(&self.host, source, chat.text());
            } else if let Some(text) = message.beacon_text_fields() {
                self.inbox.label(
                    &self.session,
                    &self.host,
                    source,
                    text.house,
                    text.slot,
                    &text.text_units(),
                );
            } else if service
                .loading_departure_source(&self.session, incoming.source, &message)?
                .is_some()
            {
                if incoming.source == self.desktop || live.startup_pending() {
                    return Ok(Step::Finished(ExternalMatchResult::Disconnected));
                }
                let (rt, _) = self.host.tick_parts().context("no world for departure")?;
                // ProcessGlobalPackets 0x0048D81A retires just this endpoint.
                network_match::receive_departure(
                    &mut self.session,
                    &mut rt.simulation,
                    live,
                    incoming.source,
                );
            }
        }
        ensure!(
            !live.has_terminal_network_error(),
            "terminal LAN transport error"
        );
        let (speed, fps) = sim_tick::local_pacing_inputs(&self.host, Some(live), 2);
        let now_ms = frame_pacer::wall_clock_ms();
        let resume = if sim_tick::pending_network_wait(&self.host) {
            FrameResume::NetworkWait
        } else if self.host.house_outcome_wait_pending() {
            FrameResume::OutcomeWait
        } else if sim_tick::pending_trigger_movie(&self.host) {
            FrameResume::Client(sim_tick::InterruptedFrame::TriggerMovie)
        } else {
            if !pacer.should_admit(now_ms, speed, fps, false) {
                return Ok(Step::Waiting);
            }
            let start = pacer.admitted_frame_start_ms(now_ms, speed, fps);
            pacer.record_admitted_frame(start);
            live.begin_processing(now_ms as u32);
            FrameResume::None
        };
        let (rt, checksums) = self.host.tick_parts().context("no world for LAN frame")?;
        let mut network = NetworkFrame {
            latency_fudge: self.session.latency_fudge(),
            frame_checksums: Some(checksums),
            live_network: Some(live),
        };
        let due = if matches!(resume, FrameResume::None) {
            rt.simulation.take_due_commands()
        } else {
            Vec::new()
        };
        let visits = mobile_factories(rt);
        let mut effects = FrameEffects::empty()
            .with_network_commands(&mut network)
            .with_production_strip(&visits);
        let frame = resume.run(rt, &due, TickLane::Ordinary, &mut effects)?;
        for event in frame.lifecycle_outputs {
            if let LifecycleOutput::LatencyFudgeChanged { value, .. } = event {
                self.session.set_latency_fudge(value);
            }
        }
        ensure!(
            frame.network_failure.is_none() && rt.simulation.pending_network_failure().is_none(),
            "lockstep checksum mismatch"
        );
        ensure!(
            rt.simulation.pending_network_interruption().is_none(),
            "LAN connection interrupted"
        );
        // Wait for the synchronized EXIT to execute (0x004C7917) before
        // closing the transport. Disconnecting earlier can strand the seat.
        if rt.simulation.quit_requested() {
            let result = match self.phase {
                Phase::Leaving(outcome) => outcome,
                _ => ExternalMatchResult::Quit,
            };
            return Ok(Step::Finished(result));
        }
        // Remote EXIT (Execute_DoList 0x0064C9B1) retires one command
        // source, which can differ from both its row and its launch index.
        // A later global departure for that source becomes a no-op.
        for sender in rt.simulation.take_departed_senders() {
            let Some(source) =
                network_match::house_source(&self.session, &rt.simulation, i32::from(sender))
            else {
                continue;
            };
            if source == 0 {
                return Ok(Step::Finished(ExternalMatchResult::Disconnected));
            }
            network_match::destroy_connection(
                &mut self.session,
                &mut rt.simulation,
                source,
                ConnectionError::Left,
                Some(live),
            );
        }
        if !frame.tick.frame_committed {
            return Ok(Step::Waiting);
        }
        if let Some((outcome, winners)) = crate::app::cncnet::running_match_result(
            ExternalMatchResult::Quit,
            &self.session,
            Some(&rt.simulation),
        ) && matches!(
            outcome,
            ExternalMatchResult::Won | ExternalMatchResult::Lost
        ) {
            if outcome == ExternalMatchResult::Lost && winners.is_none() {
                // MPlayer_Defeated 0x004FC0B0 can remove one player while
                // the others continue. Send only EXIT to retire our timing
                // row, and stop publishing the defeated player's revealed map.
                if self.phase == Phase::Playing {
                    self.queue_exit(outcome)?;
                }
                return Ok(Step::Waiting);
            }
            return Ok(Step::Finished(outcome));
        }
        Ok(Step::Committed)
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        lan_service::close(
            &mut self.service,
            self.live.as_mut(),
            &self.session,
            "Harness",
        );
        if let Some(live) = self.live.take() {
            live.into_transport()
                .service_before_close(frame_pacer::wall_clock_bucket);
        }
    }
}

// The ordinary sidebar visits the local factories to let completed mobile
// units exit. Building placement remains an explicit player order.
fn mobile_factories(rt: &SimRuntime) -> Vec<ProductionFactoryVisit> {
    use ProductionCategory::{Aircraft, Infantry, Ship, Vehicle};
    let sim = &rt.simulation;
    let Some(house) = sim.session().current_house() else {
        return Vec::new();
    };
    let factories = sim.production().factories();
    [Infantry, Vehicle, Aircraft, Ship]
        .into_iter()
        .filter_map(|category| {
            let factory = factories.view(house, category)?;
            Some(ProductionFactoryVisit {
                type_id: factory.object?.type_id,
                category,
                construction_order: factory.construction_order(),
            })
        })
        .collect()
}

#[cfg(all(test, tests_app))]
mod tests {
    use super::*;

    #[test]
    fn guest_accepts_only_distinct_loopback_seats() {
        let host = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 30201);
        let mut direct = DirectSpawn {
            local_port: 30202,
            peers: vec![Some(host), None],
        };
        assert_eq!(desktop_endpoint(&direct).unwrap(), host);
        direct.local_port = host.port();
        assert!(desktop_endpoint(&direct).is_err());
        direct.local_port = 30202;
        direct.peers[0] = Some(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, host.port()));
        assert!(desktop_endpoint(&direct).is_err());
        direct.peers.swap(0, 1);
        assert!(desktop_endpoint(&direct).is_err());
    }

    #[test]
    fn middle_guest_admits_an_entire_mesh_but_never_a_duplicate_or_missing_peer() {
        let endpoint = |port| SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
        let mut direct = DirectSpawn {
            local_port: 30203,
            peers: vec![
                Some(endpoint(30201)),
                Some(endpoint(30202)),
                None,
                Some(endpoint(30204)),
            ],
        };
        assert_eq!(desktop_endpoint(&direct).unwrap(), endpoint(30201));
        direct.peers[3] = direct.peers[1];
        assert!(desktop_endpoint(&direct).is_err());
        direct.peers[3] = None;
        assert!(desktop_endpoint(&direct).is_err());
    }
}
