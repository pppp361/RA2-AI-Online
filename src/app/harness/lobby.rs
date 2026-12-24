//! The original Skirmish Start button is the only owner of launch choices.
//! MCP publishes a one-use invitation. It cannot send a scenario to the GUI.

use std::fs;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::app::AppState;
use crate::app::external_launch::{ExternalLaunchMode, ExternalLaunchProgress};
use crate::app::frontend::cncnet_spawn::DirectSpawn;
use crate::app::lan_service::LanService;
use crate::app::match_bootstrap::{OrdinaryMatchSeedClock, read_match_seed};
use crate::app::match_runtime::session::MatchSession;
use crate::app::shell_network_setup::NetworkSetupProtocol;
use crate::map::source;
use crate::skirmish_launch::{
    HostRules, SkirmishHumanSlot, SkirmishLaunchSession, SkirmishLocalSlot,
};
use crate::skirmish_modes::MpModeClass;
use crate::ui::skirmish_shell::{SkirmishAiRowType, SkirmishShellState};

pub(super) const MAX_PARTICIPANTS: usize = 1 + SkirmishShellState::HARNESS_MODEL_COUNT as usize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Offer {
    ticket: String,
    port: u16,
    agent_port: u16,
}

// The seat file stays inside this registration's private directory. The
// canonical session also carries the host's rule switches, distinct from
// the agent's input limits, which do not change the simulation's rules.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Launch {
    pub session: SkirmishLaunchSession,
    pub seed: u32,
    map: String,
    seat: usize,
    pub max_orders: usize,
    pub cooldown_ticks: u32,
    #[serde(default)]
    pub full_map: bool,
    /// Pins a permitted read to the exact map transferred to this guest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    static_sha256: Option<String>,
    source: usize,
    ports: Vec<u16>,
}

impl Launch {
    pub(super) fn guest() -> Result<Self> {
        let launch: Self = read_local(Path::new("launch.json"), 1024 * 1024)?;
        launch.into_guest(&std::path::absolute("spawnmap.ini")?)
    }

    fn into_guest(mut self, map: &Path) -> Result<Self> {
        let game = &mut self.session;
        ensure!(
            game.local_player_index == 0
                && (2..=MAX_PARTICIPANTS).contains(&game.humans.len())
                && self.source > 0
                && self.source < game.humans.len()
                && self.ports.len() == game.humans.len()
                && self
                    .ports
                    .iter()
                    .enumerate()
                    .all(|(i, p)| *p != 0 && !self.ports[..i].contains(p))
                && game
                    .humans_with_house_leaders()
                    .all(|(i, _, leader)| i == leader)
                && game.humans.iter().all(|h| !h.is_observer())
                && game.humans[0].raw_slot_index == Some(0)
                && game.humans[self.source]
                    .raw_slot_index
                    .is_some_and(|row| row != 0 && usize::from(row) + 1 == self.seat)
                && game.ai_player_count == i32::try_from(game.opponents.len())?
                && game.bot_seats().is_empty()
                && game.house_roster_is_consistent(),
            "invalid guest roster"
        );
        ensure!(
            matches!(
                game.mode.class,
                MpModeClass::Battle | MpModeClass::FreeForAll
            ) && (1..=32).contains(&self.max_orders)
                && self.cooldown_ticks <= 150
                && self.cooldown_ticks % 15 == 0,
            "invalid game options"
        );
        ensure!(
            game.selected_map_file.as_deref().map(Path::new) == Some(map),
            "the guest map must be local to this launch"
        );
        game.local_player_index = self.source;
        Ok(self)
    }

    pub(super) fn guest_transport(&self) -> DirectSpawn {
        self.transport(self.source)
    }

    fn transport(&self, source: usize) -> DirectSpawn {
        DirectSpawn {
            local_port: self.ports[source],
            peers: self
                .ports
                .iter()
                .enumerate()
                .map(|(i, &port)| {
                    (i != source).then_some(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port))
                })
                .collect(),
        }
    }
}

fn read_local<T: serde::de::DeserializeOwned>(path: &Path, limit: u64) -> Result<T> {
    let mut data = Vec::new();
    fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut data)?;
    ensure!(data.len() as u64 <= limit, "oversized local configuration");
    Ok(serde_json::from_slice(&data)?)
}

fn message(zh: &'static str, en: &'static str) -> &'static str {
    if crate::i18n::selected_language().starts_with("zh") {
        zh
    } else {
        en
    }
}

fn waiting() -> &'static str {
    message(
        "请先让 Agent 调用 join_match 等候，再点击开始。",
        "Ask your agent to call join_match, then click Start.",
    )
}

impl Offer {
    fn read(root: &Path) -> Result<Self> {
        let path = root.join("waiting.json");
        let offer: Self = read_local(&path, 1024).context(waiting())?;
        ensure!(
            offer.ticket.len() == 32
                && offer.ticket.bytes().all(|c| c.is_ascii_hexdigit())
                && offer.port != 0
                && offer.agent_port != 0
                && fs::metadata(path)?
                    .modified()?
                    .elapsed()
                    .is_ok_and(|age| age < Duration::from_secs(7)),
            "{}",
            waiting()
        );
        Ok(offer)
    }

    // No remote IP, file path, command or game options come from this socket.
    // The broker releases only its reserved UDP port before starting the peer.
    fn prepare(&self) -> Result<TcpStream> {
        let endpoint = SocketAddrV4::new(Ipv4Addr::LOCALHOST, self.port);
        let mut stream = TcpStream::connect_timeout(&endpoint.into(), Duration::from_millis(500))?;
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        stream.set_write_timeout(Some(Duration::from_millis(500)))?;
        writeln!(stream, "PREPARE {}", self.ticket)?;
        let expected = format!("READY {}\n", self.ticket);
        let mut answer = vec![0; expected.len()];
        stream.read_exact(&mut answer)?;
        ensure!(answer == expected.as_bytes(), "guest no longer waiting");
        Ok(stream)
    }

    fn start(&self, mut stream: TcpStream) -> Result<()> {
        writeln!(stream, "START {}", self.ticket)?;
        let expected = format!("OK {}\n", self.ticket);
        let mut answer = vec![0; expected.len()];
        stream.read_exact(&mut answer)?;
        ensure!(answer == expected.as_bytes(), "guest launch declined");
        Ok(())
    }
}

/// Only the UI uses an AI-shaped row to receive the shell's normal random
/// country/colour draws. Promote the selected raw rows before House creation.
fn promote(
    mut game: SkirmishLaunchSession,
    seats: &[(usize, String)],
) -> Result<SkirmishLaunchSession> {
    ensure!(
        game.humans.len() == 1
            && game.local_player_index == 0
            && !game.local_player().is_observer(),
        "{}",
        message(
            "请选择参战国家，真人不能使用观察者席位。",
            "Select a country to play instead of Observer."
        )
    );
    ensure!(
        matches!(
            game.mode.class,
            MpModeClass::Battle | MpModeClass::FreeForAll
        ),
        "{}",
        message(
            "请选择作战或自由交战模式。",
            "Choose Battle or Free for All."
        )
    );
    if game.local_player().name.trim().is_empty() {
        game.local_player_mut().name = "Human".into();
    }
    for (row, name) in seats {
        ensure!(
            !name.trim().is_empty()
                && name.encode_utf16().count() <= 16
                && !name.chars().any(char::is_control)
                && game
                    .humans
                    .iter()
                    .all(|p| !p.name.eq_ignore_ascii_case(name)),
            "{}",
            message(
                "请在群聊中为每位参战者设置不同的代号。",
                "Choose distinct player names in Chat."
            )
        );
        let index = game
            .opponents
            .iter()
            .position(|slot| usize::from(slot.raw_slot_index) == *row && *row > 0)
            .context("the selected model seat is no longer present")?;
        let selected = game.opponents.remove(index);
        game.humans.push(SkirmishHumanSlot {
            raw_slot_index: Some(selected.raw_slot_index),
            name: name.clone(),
            role: Default::default(),
            slot: SkirmishLocalSlot {
                country: selected.country,
                country_random: selected.country_random,
                color_index: selected.color_index,
                color_random: selected.color_random,
                start_position: selected.start_position,
                team: selected.team,
            },
        });
    }
    ensure!(
        game.humans_with_house_leaders()
            .all(|(i, _, leader)| i == leader),
        "{}",
        message(
            "请给每个参战玩家选择不同的起点或随机起点。",
            "Choose separate start positions or Random."
        )
    );
    game.ai_player_count = i32::try_from(game.opponents.len())?;
    game.use_live_house_rows();
    if game.mode.class == MpModeClass::FreeForAll {
        for (source, role) in game.free_for_all_source_roles() {
            game.humans[source].role = role;
        }
    }
    ensure!(
        !game.all_allied(),
        "{}",
        message(
            "请设置至少两个对立阵营。",
            "Choose at least two opposing teams."
        )
    );
    Ok(game)
}

/// Hold the admitted transport off the service loop while the page slides
/// away. A failed invitation leaves the live shell and session untouched.
pub(crate) struct Host {
    session: MatchSession,
    service: LanService,
    protocol: Option<NetworkSetupProtocol>,
    speed: i32,
    on_return: SkirmishReturn,
}

/// Only an invitation started in this window owns a return to 0x102.
/// Ordinary direct launches still report to their external launcher and exit.
pub(crate) struct SkirmishReturn {
    closed: Vec<PathBuf>,
    active: PathBuf,
}

impl SkirmishReturn {
    fn signal(&self) {
        for path in &self.closed {
            if let Err(error) = fs::write(path, []) {
                log::warn!("Could not signal the local guest on return: {error}");
            }
        }
        let _ = fs::remove_file(&self.active);
    }

    pub(crate) fn finish(self, state: &mut AppState) {
        let matched = &mut state.match_state;
        let name = state
            .frontend
            .multiplayer_shell_runtime
            .local_participant()
            .name;
        crate::app::lan_service::close(
            &mut matched.lan_service,
            matched.live_network.as_mut(),
            &matched.session,
            &name,
        );
        matched.session.leave_network();
        state.frontend.network_setup_protocol = None;
        state.external_launch = Default::default();
        state.process_assets.use_own_personal_rules();
        self.signal();
        state
            .frontend
            .chrome
            .set_shell_route(crate::app::shell_route::ShellRoute::Skirmish);
    }
}

impl Host {
    pub(crate) fn prepare(
        state: &mut AppState,
        game: SkirmishLaunchSession,
        rows: &[(usize, u8)],
    ) -> Result<Self> {
        ensure!(
            state.match_state.lan_service.is_none() && state.match_state.live_network.is_none(),
            "another match owns the network"
        );
        let shell = &state.frontend.skirmish_shell_state;
        // The ordinary shell rebuilds resolved opponent rows and can lose
        // module metadata. Check the actual selections before admission.
        ensure!(
            game.bot_seats().is_empty()
                && !shell
                    .opponents()
                    .iter()
                    .any(|seat| matches!(seat.row_type, SkirmishAiRowType::Bot(_))),
            "{}",
            message(
                "本局可加入普通电脑，请移除外部脚本机器人。",
                "Keep ordinary computer players only, remove bot modules."
            )
        );
        let root = PathBuf::from(
            std::env::var_os("VERA20K_HARNESS_LOBBY").context("请打开 RA2 AI Online.exe")?,
        );
        ensure!(
            (1..MAX_PARTICIPANTS).contains(&rows.len()),
            "invalid model count"
        );
        let mut seats = Vec::new();
        let mut offers = Vec::new();
        let mut directories = Vec::new();
        for (i, &(row, number)) in rows.iter().enumerate() {
            ensure!(
                (1..=SkirmishShellState::HARNESS_MODEL_COUNT).contains(&number)
                    && !rows[..i].iter().any(|(_, n)| *n == number),
                "duplicate model"
            );
            let offer =
                Offer::read(&root.join("slots").join(number.to_string())).with_context(|| {
                    format!("{} · {} {number}", waiting(), message("大模型", "Model"))
                })?;
            let directory = root.join("matches").join(&offer.ticket).join("agent");
            ensure!(
                directory.is_dir()
                    && !directories.contains(&directory)
                    && !offers
                        .iter()
                        .any(|o: &Offer| o.agent_port == offer.agent_port),
                "{}",
                waiting()
            );
            directories.push(directory);
            offers.push(offer);
            seats.push((row, SkirmishShellState::harness_name(number)));
        }
        let mut game = promote(game, &seats)?;
        let config = state
            .config
            .game_config()
            .context("missing retail configuration")?;
        let original = game.selected_map_file.as_deref().context("select a map")?;
        let assets = state
            .process_assets
            .manager()
            .context("retail data unavailable")?;
        ensure!(
            !assets.mod_selected() && !crate::map::rmg::is_seed_selection(original),
            "{}",
            message(
                "大模型对局请使用原版规则和已有地图。",
                "Choose stock rules and an existing scenario for this match."
            )
        );
        let source = source::load_network_map_ini(&config.paths.ra2_dir, original, assets)
            .context(message(
                "无法读取所选联机地图，请重新选择。",
                "Cannot load this map for direct play.",
            ))?
            .source;
        let (len, digest) = source
            .physical_identity()
            .context("map has no transferable source")?;
        let bytes = source::prepare_transfer_map_source(&source, assets)?.read(digest, len)?;
        let map = Path::new(original)
            .file_name()
            .context("invalid map name")?
            .to_string_lossy()
            .into_owned();
        game.options.host_rules = HostRules::from_own(state.process_assets.personal_rules());
        game.options.harness_assist = shell.harness_assist();
        game.options.harness_transfer = shell.harness_transfer();
        let seed = shell
            .harness_seed()
            .unwrap_or_else(|| read_match_seed(&mut OrdinaryMatchSeedClock).value);
        let speed = game.options.game_speed;
        let host_port = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?
            .local_addr()?
            .port();
        let mut launch = Launch {
            session: game,
            map,
            seed,
            seat: 0,
            source: 0,
            ports: std::iter::once(host_port)
                .chain(offers.iter().map(|o| o.agent_port))
                .collect(),
            max_orders: shell.harness_max_orders(),
            cooldown_ticks: shell.harness_cooldown_ticks(),
            full_map: shell.harness_full_map(),
            static_sha256: shell.harness_static_map().then(|| digest.to_string()),
        };
        for (i, directory) in directories.iter().enumerate() {
            let file = directory.join("spawnmap.ini");
            fs::write(&file, &bytes)?;
            launch.session.selected_map_file =
                Some(file.to_str().context("map path is not UTF-8")?.to_owned());
            launch.source = i + 1;
            launch.seat = seats[i].0 + 1;
            fs::write(directory.join("launch.json"), serde_json::to_vec(&launch)?)?;
        }
        let direct = launch.transport(0);
        let mut session = state.match_state.session.clone();
        let mut protocol = None;
        let service = crate::app::lan_service_driver::begin_direct_spawn(
            Some(config),
            None,
            &mut protocol,
            &state.shell_layout,
            &mut session,
            &mut state.process_assets,
            launch.session,
            direct,
            seed,
        )?
        .with_team_beacons();
        // Leave all invitations intact if one selected listener has gone away.
        let streams = offers
            .iter()
            .map(Offer::prepare)
            .collect::<Result<Vec<_>>>()
            .context(waiting())?;
        let active = root.join("human").join("active.txt");
        fs::write(
            &active,
            offers
                .iter()
                .map(|o| o.ticket.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        )?;
        let mut on_return = SkirmishReturn {
            active,
            closed: Vec::new(),
        };
        for ((offer, stream), directory) in offers.iter().zip(streams).zip(directories) {
            on_return.closed.push(directory.join("human.closed"));
            if let Err(error) = offer.start(stream) {
                on_return.signal();
                return Err(error.context(waiting()));
            }
        }
        Ok(Self {
            session,
            service,
            protocol,
            speed,
            on_return,
        })
    }

    pub(crate) fn enter(self, state: &mut AppState) {
        state.settings.choose_game_speed(self.speed);
        let transcripts = &mut state.harness_menu.transcripts;
        transcripts.clear();
        let human = self.on_return.active.with_file_name("chat.jsonl");
        let _ = fs::remove_file(&human);
        transcripts.push(human);
        transcripts.extend(
            self.on_return
                .closed
                .iter()
                .map(|path| path.with_file_name("chat.jsonl")),
        );
        state.harness_return = Some(self.on_return);
        state.frontend.network_setup_protocol = self.protocol;
        state.match_state.session = self.session;
        state.match_state.lan_service = Some(self.service);
        state.external_launch.begin(ExternalLaunchProgress {
            mode: ExternalLaunchMode::Direct,
            source_index: Some(0),
            ..Default::default()
        });
    }
}

#[cfg(all(test, tests_app))]
mod tests {
    use super::*;
    use crate::skirmish_launch::{
        AiDifficulty, LaunchCountry, LaunchStartPosition, LaunchTeam, battle_session,
    };

    #[test]
    fn guest_uses_the_human_launch_but_owns_only_the_second_source() {
        let mut game = battle_session(
            "spawnmap.ini",
            &[(LaunchCountry::Russia, AiDifficulty::Hard)],
        );
        game.local_player_mut().name = "玩家".into();
        let launch = Launch {
            session: promote(game, &[(1, "盟友".into())]).unwrap(),
            map: "picked.map".into(),
            seed: 7,
            seat: 2,
            source: 1,
            ports: vec![30201, 30202],
            max_orders: 4,
            cooldown_ticks: 15,
            full_map: true,
            static_sha256: None,
        };
        let packet = serde_json::to_vec(&launch).unwrap();
        let decode = || serde_json::from_slice::<Launch>(&packet).unwrap();
        assert!(decode().into_guest(Path::new("another.ini")).is_err());
        let guest = decode().into_guest(Path::new("spawnmap.ini")).unwrap();
        assert_eq!(launch.session.local_player_index, 0);
        assert_eq!(guest.session.local_player_index, 1);
        assert_eq!(guest.session.humans[0].name, "玩家");
        assert_eq!(guest.session.local_slot().country, LaunchCountry::Russia);
        assert!(guest.session.opponents.is_empty());
        assert!(guest.full_map);
        assert_eq!(
            (guest.seed, guest.max_orders, guest.cooldown_ticks),
            (7, 4, 15)
        );
    }

    #[test]
    fn moving_a_non_first_opponent_keeps_other_computers_and_original_seats() {
        let mut game = battle_session(
            "test.map",
            &[
                (LaunchCountry::America, AiDifficulty::Easy),
                (LaunchCountry::America, AiDifficulty::Hard),
            ],
        );
        game.opponents[1].raw_slot_index = 3;
        game.opponents[1].team = LaunchTeam::Team(1);
        game.opponents[1].start_position = LaunchStartPosition::Position(2);
        let game = promote(game, &[(3, "Bravo".into())]).unwrap();
        assert_eq!(game.humans.len(), 2);
        assert_eq!(game.humans[1].raw_slot_index, Some(3));
        assert_eq!(game.humans[1].slot.team, LaunchTeam::Team(1));
        assert_eq!(
            game.humans[1].slot.start_position,
            LaunchStartPosition::Position(2)
        );
        assert_eq!(game.humans[1].slot.color_index, 2);
        assert_eq!(game.ai_player_count, 1);
        assert_eq!(game.opponents[0].raw_slot_index, 1);
        assert!(promote(game, &[(1, "Bravo".into())]).is_err());
    }

    #[test]
    fn third_guest_keeps_its_own_seat_and_reaches_all_other_sources() {
        let game = battle_session(
            "spawnmap.ini",
            &[(LaunchCountry::America, AiDifficulty::Hard); 3],
        );
        let seats = [(1, "朱雀".into()), (2, "青龙".into()), (3, "白虎".into())];
        assert!(promote(game.clone(), &[(1, "A".into()), (2, "a".into())]).is_err());
        let launch = Launch {
            session: promote(game, &seats).unwrap(),
            map: "four.map".into(),
            seed: 3,
            seat: 4,
            source: 3,
            ports: vec![30200, 30201, 30202, 30203],
            max_orders: 4,
            cooldown_ticks: 0,
            full_map: false,
            static_sha256: None,
        }
        .into_guest(Path::new("spawnmap.ini"))
        .unwrap();
        assert_eq!(launch.session.local_player().name, "白虎");
        let direct = launch.guest_transport();
        assert_eq!(direct.local_port, 30203);
        assert_eq!(
            direct
                .peers
                .iter()
                .map(|p| p.map(|a| a.port()))
                .collect::<Vec<_>>(),
            [Some(30200), Some(30201), Some(30202), None]
        );
    }
}
