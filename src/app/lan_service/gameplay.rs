//! The gameplay transport boundary (native 697B70): moving the setup socket into
//! the live command owner, returning it afterwards, and sending raw bytes to sources.

use crate::app::match_runtime::network_quality::{NetworkQualityReport, NetworkQualityStats};
use crate::app::match_runtime::session::{MatchSession, SessionMode};
use crate::app::match_runtime::sim_host::{SimHost, SimWrite};
use crate::app::process_assets::ProcessAssets;
use crate::net::global::GlobalDestination;
use crate::net::live_commands::{LiveCommandMode, LiveCommandSession};
use crate::net::reliable::RetryTiming;
use crate::util::config::GameConfig;

use super::{LanService, direct, gameplay_connections};

/// Session697B70 binds source nodes to the actual constructed House table.
/// The same physical transport used for discovery/loading enters the command
/// owner; no private peer is inferred from a colour or UI row.
pub fn install_gameplay(
    capture_running: bool,
    game_config: Option<&GameConfig>,
    lan_service: &mut Option<LanService>,
    live_network: &mut Option<LiveCommandSession>,
    session: &MatchSession,
    sim_runtime: &mut SimHost,
    process_assets: &mut ProcessAssets,
) -> anyhow::Result<()> {
    let session_mode = session.active_mode(sim_runtime.runtime().map(|rt| rt.simulation.session()));
    if !matches!(session_mode, SessionMode::Lan | SessionMode::Wol)
        || (capture_running && lan_service.is_none())
    {
        return Ok(());
    }
    anyhow::ensure!(
        session_mode == SessionMode::Lan,
        "Internet games are unavailable. Start a direct LAN game instead."
    );
    let build_version = lan_service
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("LAN transport was not opened"))?
        .build_version()
        .to_owned();
    // VERA: the rules digest leaves the original game's terrain files out. A
    // match whose map names a tile the original game lacks read this game
    // folder's, so its start names them (`ProcessAssets::match_terrain_digest`).
    // Asked before the agreement, which loads a theater for a seed's map.
    let terrain = process_assets
        .match_terrain_digest()
        .map_err(anyhow::Error::msg)?;
    // Direct peers compare their builds and rules before starting lockstep.
    let mut multiplayer = crate::app::shell_network_setup::agreement::local(
        &build_version,
        game_config,
        session,
        process_assets,
    )?;
    // VERA: and whether Ares plays in the match as it loaded, which the
    // room's digest leaves to the start (`agreement::start_rules`).
    let rules = &sim_runtime
        .runtime()
        .ok_or_else(|| anyhow::anyhow!("LAN startup has no constructed world"))?
        .resources
        .rules;
    multiplayer.rules_digest = crate::app::shell_network_setup::agreement::start_rules(
        multiplayer.rules_digest,
        terrain.as_deref(),
        rules,
    );
    // VERA: and what the simulation took from this game's picture and model
    // files, which no room compares (`RuleSet::file_inputs_hash`): a
    // building's unfolding or an animation's length that differs between two
    // games would take their battles apart in mid-match.
    let file_inputs = rules.file_inputs_hash();
    // The refusal's box names three files; the log names them all.
    let picture_files = crate::app::shell_network_setup::agreement::match_picture_files(
        sim_runtime,
        process_assets,
    );
    if !picture_files.is_empty() {
        log::info!(
            "Game files that change what this start certifies of pictures and models: {}",
            picture_files.join(", ")
        );
    }
    crate::app::shell_network_setup::agreement::log_rules_parts(session, process_assets);
    let sim = &sim_runtime
        .runtime()
        .ok_or_else(|| anyhow::anyhow!("LAN startup has no constructed world"))?
        .simulation;
    let startup_transport = lan_service
        .as_ref()
        .and_then(|service| service.transport.as_ref())
        .ok_or_else(|| anyhow::anyhow!("LAN startup transport is already owned by a match"))?;
    let (local_house, seed, connections) =
        gameplay_connections(session, sim, startup_transport.retry_timing())?;
    let host_house = if session.host() {
        local_house
    } else {
        let host_name = lan_service
            .as_ref()
            .and_then(|service| service.admitted_host.as_ref().map(|host| host.0.as_str()))
            .ok_or_else(|| anyhow::anyhow!("gameplay has no admitted host identity"))?;
        let source = session
            .network_setup()
            .and_then(|launch| {
                launch
                    .humans
                    .iter()
                    .position(|human| human.name.eq_ignore_ascii_case(host_name))
            })
            .ok_or_else(|| anyhow::anyhow!("host is absent from the admitted roster"))?;
        i8::try_from(
            crate::app::match_runtime::network_match::source_house(session, sim, source)
                .ok_or_else(|| anyhow::anyhow!("host has no constructed House"))?,
        )
        .map_err(|_| anyhow::anyhow!("host House index cannot be encoded by the command channel"))?
    };
    // The loading wait may already have retired a source684596. Initialize
    // timing from MatchSession's accepted connected roster before the first
    // shared frame; `gameplay_connections` built the private connections from
    // the same roster.
    let source_houses = session
        .network_connected_source_indices()
        .iter()
        .map(|&source| {
            let house =
                crate::app::match_runtime::network_match::source_house(session, sim, source)
                    .ok_or_else(|| anyhow::anyhow!("connected source has no constructed House"))?;
            i8::try_from(house)
                .map_err(|_| anyhow::anyhow!("connected House index cannot be encoded"))
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    let full_houses = session
        .network_setup()
        .ok_or_else(|| anyhow::anyhow!("gameplay has no frozen original admission"))?
        .humans
        .iter()
        .enumerate()
        .map(|(source, human)| {
            let row = if session.campaign_room().is_some() {
                session
                    .network_source_sender(source)
                    .and_then(|sender| u8::try_from(sender).ok())
            } else {
                human.raw_slot_index
            }
            .ok_or_else(|| anyhow::anyhow!("admitted human has no shared setup row"))?;
            let house =
                crate::app::match_runtime::network_match::source_house(session, sim, source)
                    .ok_or_else(|| anyhow::anyhow!("admitted source has no constructed House"))?;
            Ok((
                row,
                i8::try_from(house)
                    .map_err(|_| anyhow::anyhow!("original House cannot be encoded"))?,
            ))
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    let active_rows = session
        .network_connected_source_indices()
        .iter()
        .map(|&source| {
            let row = if session.campaign_room().is_some() {
                session
                    .network_source_sender(source)
                    .and_then(|sender| u8::try_from(sender).ok())
            } else {
                session
                    .network_setup()
                    .and_then(|launch| launch.humans.get(source))
                    .and_then(|human| human.raw_slot_index)
            };
            row.ok_or_else(|| anyhow::anyhow!("active human has no shared setup row"))
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    // Native LAN 5DD2DF/5DD49F uses a fixed cadence independent of game speed.
    let frame_send_rate = const { std::num::NonZeroU8::new(5).unwrap() };
    let rate = std::num::NonZeroU32::from(frame_send_rate);
    let sim = &mut sim_runtime
        .write_sim(SimWrite::Network)
        .expect("constructed world")
        .simulation;
    sim.network_command_queues()
        .install_timing(host_house, frame_send_rate, source_houses);
    let agreement = crate::net::live_commands::StartupAgreement::new(
        full_houses,
        active_rows,
        seed,
        sim.session()
            .network_max_ahead_frames()
            .expect("installed network MaxAhead"),
        sim.session()
            .network_command_timing()
            .expect("installed timing")
            .frames_per_second(),
        rate,
        sim.state_hash(),
        file_inputs,
        &multiplayer.version,
        &multiplayer.rules_digest,
    )?;
    {
        let service = lan_service.as_mut().ok_or_else(super::closed_visit)?;
        let scope = service
            .setup_scope()
            .ok_or_else(|| anyhow::anyhow!("LAN gameplay has no final accepted scope"))?;
        service
            .transport
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("LAN gameplay lost its transport"))?
            .set_lan_scope(scope)?;
    }
    let mut transport = lan_service
        .as_mut()
        .ok_or_else(super::closed_visit)?
        .transport
        .take()
        .ok_or_else(|| anyhow::anyhow!("LAN startup transport is already owned by a match"))?;
    *transport.connections_mut() = connections;
    // MainPrepareSession52EA18/52EA4F selects these after CreateConnections.
    // Keep validation above transactional: a failed binding retains the socket.
    let (private, global) = RetryTiming::lan_gameplay(|| transport.global().mean_response_time());
    transport.set_retry_timing(private, true);
    transport.global_mut().set_timing(global);
    let live = LiveCommandSession::new(
        agreement,
        transport,
        local_house,
        seed,
        rate,
        LiveCommandMode::Lan,
        None,
    )?;
    *live_network = Some(live);
    Ok(())
}

/// End private channels on leaving gameplay, retaining the LAN visit's same
/// socket pair for BB. It is dropped only when that visit itself ends.
///
/// Returns the local network quality report, if one was recorded.
#[must_use]
pub fn return_transport(
    sim_runtime: &SimHost,
    live_network: &mut Option<LiveCommandSession>,
    network_quality: &mut NetworkQualityStats,
    _session: &mut MatchSession,
    lan_service: &mut Option<LanService>,
) -> Option<NetworkQualityReport> {
    crate::app::match_runtime::network_quality::capture_pending_desync(
        sim_runtime,
        live_network.as_ref(),
        network_quality,
    );
    let report = crate::app::match_runtime::network_quality::close(network_quality);
    let Some(live) = live_network.take() else {
        return report;
    };
    if let Some(service) = lan_service.as_mut() {
        let mut transport = live.into_transport();
        transport.connections_mut().reset();
        transport.clear_lan_scope();
        service.transport = Some(transport);
        service.clear_setup();
    }
    report
}

pub fn send_bytes(
    lan_service: Option<&mut LanService>,
    live_network: Option<&mut LiveCommandSession>,
    bytes: &[u8],
    destination: GlobalDestination,
    reliable: bool,
) -> bool {
    if let Some(live) = live_network {
        live.send_global(bytes, reliable, destination)
    } else {
        lan_service.is_some_and(|service| service.send(bytes, destination, reliable))
    }
}

pub fn send_sources(
    mut lan_service: Option<&mut LanService>,
    mut live_network: Option<&mut LiveCommandSession>,
    session: &MatchSession,
    bytes: &[u8],
    sources: impl IntoIterator<Item = usize>,
) {
    for source in sources {
        if let Some(endpoint) = session.network_endpoint(source) {
            send_bytes(
                lan_service.as_deref_mut(),
                live_network.as_deref_mut(),
                bytes,
                direct(endpoint),
                true,
            );
        }
    }
}
