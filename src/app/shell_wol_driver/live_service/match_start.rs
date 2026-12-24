//! Cleanup for legacy shell fixtures. This distribution has no Internet
//! admission, relay startup, timing exchange or spectator connection.

use super::end_room;
use crate::app::audio_runtime::AppAudioRuntime;
use crate::app::diagnostics::state::DiagnosticsState;
use crate::app::frontend::shell_art::ShellArt;
use crate::app::frontend::shell_layout::ShellLayout;
use crate::app::frontend::state::FrontendState;
use crate::app::maps::Maps;
use crate::app::match_runtime::state::MatchState;
use crate::app::persistence::options_profile::RetailOptionsProfile;
use crate::app::process_assets::ProcessAssets;
use crate::app::renderer_state::RendererState;
use crate::app::shell_wol::live_service::LiveService;
use crate::app::shell_wol::live_service::match_start::begin_spawned_exit_cleanup;
use crate::app::strings::Strings;
use crate::app::PlatformState;
use crate::util::time::Instant;

pub(super) fn cancel_watch_start(
    shell_art: &mut ShellArt,
    frontend: &mut FrontendState,
    shell_layout: &ShellLayout,
    maps: &Maps,
    window: &crate::app::state::PlatformWindow,
    match_state: &mut MatchState,
    service: &mut LiveService,
) {
    service.stop_watching();
    end_room(frontend, window, match_state, service);
    if match_state.session.network_setup().is_some() || frontend.network_setup_protocol.is_some() {
        let session_mode = match_state.session_mode();
        crate::app::shell_network_setup::abandon_for_wol_runner(
            shell_art,
            frontend.wol.as_ref(),
            &mut frontend.multiplayer_shell_runtime,
            &mut frontend.multiplayer_setup,
            &mut frontend.network_setup_protocol,
            &mut frontend.skirmish_shell_state,
            shell_layout,
            maps,
            &mut match_state.lan_service,
            &mut match_state.session,
            session_mode,
        );
    }
}

/// Browser engine exit: retire the external launch's online visit through
/// the ordinary cleanup owner, so an unacknowledged `finish` still settles
/// before notifying the host and stopping the event loop.
#[cfg(all(feature = "wasm", target_arch = "wasm32", target_os = "unknown"))]
pub(crate) fn discard_spawned_visit(frontend: &mut FrontendState) {
    if !crate::app::shell_wol::spawned_visit(frontend.wol.as_ref()) {
        return;
    }
    let Some(mut visit) = frontend.wol.take() else {
        return;
    };
    if let Some(service) = visit.take_live_service() {
        frontend.online_cleanup.retire(service, Instant::now());
    }
}

/// `finish` with the result after a match, else `leave` for a failed
/// admission (or `finish` to abort a fresh pending custom-room start without
/// leaving); the process quits on its acknowledgement or the deadline.
pub(super) fn poll_spawned_exit(
    platform: &PlatformState,
    renderer: &RendererState,
    diag: &DiagnosticsState,
    frontend: &mut FrontendState,
    match_state: &mut MatchState,
    rules_source: crate::app::shell_rules::RulesSource,
    shell_rules: &crate::app::shell_rules::ShellRules,
    process_assets: &ProcessAssets,
    strings: &Strings,
    audio: &mut AppAudioRuntime,
    settings: &RetailOptionsProfile,
    external_launch: &crate::app::external_launch::ExternalLaunch,
    service: &mut LiveService,
) {
    let result = external_launch
        .result()
        .unwrap_or(crate::app::external_launch::ExternalMatchResult::Quit);
    let opponents_left = external_launch.progress().opponents_left;
    let Some(spawned) = frontend.wol.as_mut().and_then(|visit| visit.spawned_mut()) else {
        return;
    };
    let Some(deadline) = spawned.active_exit_deadline() else {
        return;
    };
    let now = Instant::now();
    if !spawned.mark_cleanup_begun() {
        begin_spawned_exit_cleanup(service, result, opponents_left, now);
    }
    if service.cleanup_settled() || now >= deadline {
        spawned.mark_quit();
        crate::app::App::start_quit_cascade(
            platform,
            renderer,
            diag,
            frontend,
            match_state,
            rules_source,
            shell_rules,
            process_assets,
            strings,
            audio,
            settings,
        );
    }
}
