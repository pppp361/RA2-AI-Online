use super::*;

// Field layout and zero-based house/start values follow the client's
// GameLobbyBase.WriteSpawnIni and AllianceHolder.WriteAlliances. These exercise
// the adapter into production launch types, not a second parser/model.
const SKIRMISH: &str = "\
[Settings]
Name=玩家 zzh
Scenario=spawnmap.ini
PlayerCount=1
Side=0
Color=2
AIPlayers=2
Seed=-2147483648
GameSpeed=1
SpecialHouseIsAlly=No
Credits=5000
Superweapons=No
AlliesAllowed=Yes
[HouseHandicaps]
Multi2=0
Multi3=2
[HouseCountries]
Multi2=8
Multi3=9
[HouseColors]
Multi2=1
Multi3=5
[SpawnLocations]
Multi1=3
Multi2=0
[Multi1_Alliances]
HouseAllyOne=1
[Multi2_Alliances]
HouseAllyOne=0
";

#[test]
fn client_skirmish_preserves_roster_options_and_native_indices() {
    let request = SpawnRequest::parse(SKIRMISH).unwrap();
    assert_eq!(request.seed, Some(0x8000_0000));
    assert_eq!(request.game_speed, 1);
    let SpawnGame::Skirmish(session) = request.game else {
        panic!("expected skirmish")
    };
    assert_eq!(session.humans[session.local_player_index].name, "玩家 zzh");
    assert_eq!(session.selected_map_file.as_deref(), Some("spawnmap.ini"));
    assert_eq!(session.local_slot().country, LaunchCountry::America);
    assert_eq!(session.local_slot().color_index, 2);
    assert_eq!(
        session.local_slot().start_position,
        LaunchStartPosition::Position(3)
    );
    assert_eq!(session.opponents[0].country, LaunchCountry::Russia);
    assert_eq!(session.opponents[0].difficulty, AiDifficulty::Hard);
    assert_eq!(
        session.opponents[0].start_position,
        LaunchStartPosition::Position(0)
    );
    assert_eq!(session.opponents[1].country, LaunchCountry::Yuri);
    assert_eq!(session.opponents[1].difficulty, AiDifficulty::Easy);
    assert_eq!(
        session.opponents[1].start_position,
        LaunchStartPosition::Auto
    );
    assert_eq!(session.local_slot().team, session.opponents[0].team);
    assert_eq!(session.local_slot().team, LaunchTeam::Team(0));
    assert_eq!(session.opponents[1].team, LaunchTeam::None);
    assert_eq!(session.required_start_count(), 3);
    assert_eq!(session.pre_fill_house_roster().created_house_count(), 5);
    assert!(session.house_roster_is_consistent());
    assert_eq!(session.options.starting_credits, 5000);
    assert!(!session.options.super_weapons);
    assert!(session.options.ally_change_allowed);
    // These defaults intentionally differ from VERA's lobby defaults.
    assert_eq!(session.options.unit_count, 0);
    assert_eq!(session.options.default_ai_difficulty, 1);
    assert!(!session.options.short_game);
    assert!(!session.options.crates);
    assert!(!session.options.build_off_ally);
}

#[test]
fn client_campaign_uses_human_difficulty_and_not_catalog_index() {
    let request = SpawnRequest::parse("\u{feff}[Settings]\nIsSinglePlayer=Yes\nScenario=ALL03MD.MAP\nCampaignID=-1\nSide=0\nRa2Mode=False\nGameSpeed=2\nDifficultyModeHuman=2\nDifficultyModeComputer=0\n").unwrap();
    assert_eq!(request.seed, None);
    assert_eq!(request.game_speed, 2);
    let SpawnGame::Campaign(campaign) = request.game else {
        panic!("expected campaign")
    };
    assert_eq!(campaign.scenario, "ALL03MD.MAP");
    assert_eq!(campaign.campaign_id, -1);
    assert_eq!(campaign.side, 0);
    assert_eq!(campaign.difficulty, 2);
    assert!(!campaign.build_off_ally);
    assert!(
        SpawnRequest::parse(
            "[Settings]\nIsSinglePlayer=Yes\nDifficultyModeHuman=1\nDifficultyModeComputer=0"
        )
        .is_err(),
        "PlayerAlwaysOnNormal must not silently change computer difficulty"
    );
}

/// A single-player launch whose one human watches, as the Skirmish page's
/// Observer: two AI or more play each other, and the spectator takes the
/// observer's colour and no start. One AI alone is no match to watch.
#[test]
fn a_lone_spectator_watches_two_ai_offline() {
    let watching = SKIRMISH
        .replace("[SpawnLocations]\nMulti1=3\n", "[SpawnLocations]\n")
        .replace(
            "[Multi1_Alliances]\nHouseAllyOne=1\n[Multi2_Alliances]\nHouseAllyOne=0\n",
            "",
        )
        + "[IsSpectator]\nMulti1=yes\n";
    let request = SpawnRequest::parse(&watching).unwrap();
    let SpawnGame::Skirmish(session) = request.game else {
        panic!("expected an offline skirmish")
    };
    assert!(session.local_player().is_observer());
    assert_eq!(
        session.local_slot().color_index,
        crate::rules::skirmish_colors::OBSERVER_PRIORITY
    );
    assert_eq!(
        session.local_slot().start_position,
        LaunchStartPosition::Auto
    );
    assert_eq!(session.opponents.len(), 2);
    let lone_ai = watching
        .replace("AIPlayers=2", "AIPlayers=1")
        .replace("Multi3=2\n", "")
        .replace("Multi3=9\n", "")
        .replace("Multi3=5\n", "");
    let error = SpawnRequest::parse(&lone_ai).unwrap_err().to_string();
    assert!(error.contains("at least two AI players"), "{error}");
}

/// `[MPColors] Color=` carries the client's colour index: YR's eight
/// priorities and VERA's extra lobby colours 9..30, or a `[Colors]` entry
/// when a Phobos build admits SkirmishUnlimitedColors. Priority 8 is the
/// observer's.
#[test]
fn spawn_colour_index_width_follows_the_phobos_capability() {
    assert!(SpawnRequest::parse(SKIRMISH).is_ok());
    let color = |value: u32| {
        SpawnRequest::parse(&SKIRMISH.replacen("Color=2", &format!("Color={value}"), 1))
    };
    assert!(color(9).is_ok() && color(30).is_ok());
    assert_eq!(color(8).is_ok(), crate::rules::PHOBOS_ENABLED);
    assert_eq!(color(31).is_ok(), crate::rules::PHOBOS_ENABLED);
}

/// One participant's multiplayer file (docs/en/spawn.md): every human `P{s}`
/// has SourceIndex `s`; this file is written by source `local`, so its
/// `[OtherK]` lists the remaining sources in ascending order.
fn network_spawn(count: usize, local: usize, extra: &str) -> String {
    let color = |source: usize| if count <= 8 { source } else { source % 8 };
    let mut text = format!(
        "[Settings]\nName=P{local}\nSide={}\nColor={}\nPlayerCount={count}\nSourceIndex={local}\n\
         Seed=77\nSpecialHouseIsAlly=No\nPort=1300\n",
        local % 10,
        color(local)
    );
    for (other, source) in (0..count).filter(|&source| source != local).enumerate() {
        text.push_str(&format!(
            "[Other{}]\nName=P{source}\nSide={}\nColor={}\nSourceIndex={source}\nIp=10.0.0.{}\n",
            other + 1,
            source % 10,
            color(source),
            source + 1
        ));
        if source != 1 {
            text.push_str(&format!("Port={}\n", 1234 + source));
        }
    }
    text + extra
}

fn parse_network(text: &str) -> NetworkSpawn {
    match SpawnRequest::parse(text).unwrap().game {
        SpawnGame::Network(network) => *network,
        other => panic!("expected a network spawn, got {other:?}"),
    }
}

#[test]
fn local_network_launch_refuses_internet_and_relay_routes() {
    let lan = network_spawn(2, 0, "");
    assert!(SpawnRequest::parse(&lan).is_ok());
    let public = lan.replace("Ip=10.0.0.2", "Ip=203.0.113.5");
    assert!(SpawnRequest::parse(&public).is_err());
    for section in ["Relay", "Tunnel"] {
        let launch = format!("{lan}\n[{section}]\nAddress=127.0.0.1:1234\n");
        assert!(SpawnRequest::parse(&launch).is_err());
    }
}

/// docs/en/spawn.md "Shared starts": two humans on one start control one
/// House. With no AI, Cooperative's partners still make the two playing
/// participants a launch needs, as a VERA room's Start Game counts them;
/// in Battle the one House alone is refused.
#[test]
fn cooperative_partners_on_one_start_count_as_two_players() {
    let battle = network_spawn(
        2,
        0,
        "[SpawnLocations]\nMulti1=0\nMulti2=0\n",
    );
    let cooperative = battle.replacen("[Settings]\n", "[Settings]\nGameMode=3\n", 1);
    let session = parse_network(&cooperative).session;
    let leaders: Vec<_> = session
        .humans_with_house_leaders()
        .map(|(.., leader)| leader)
        .collect();
    assert_eq!(leaders, [0, 0]);
    let refused = SpawnRequest::parse(&battle).unwrap_err();
    assert!(format!("{refused:#}").contains("at least two playing participants"));
}

#[test]
fn network_ai_houses_follow_every_human() {
    let session = parse_network(
        &network_spawn(
            3,
            1,
            "[HouseHandicaps]\nMulti4=1\nMulti6=0\n[HouseCountries]\nMulti4=3\nMulti6=4\n\
         [HouseColors]\nMulti4=6\nMulti6=7\n[SpawnLocations]\nMulti6=20\n",
        )
        .replacen("[Settings]\n", "[Settings]\nAIPlayers=2\n", 1),
    )
    .session;
    let rows: Vec<_> = session
        .opponents
        .iter()
        .map(|ai| ai.raw_slot_index)
        .collect();
    assert_eq!(rows, [3, 5]);
    assert_eq!(session.opponents[0].difficulty, AiDifficulty::Normal);
    assert_eq!(
        session.opponents[1].start_position,
        LaunchStartPosition::Position(20)
    );
    assert_eq!(session.required_start_count(), 5);
    assert!(session.house_roster_is_consistent());
    // A human's house is never an AI slot.
    let human_ai = network_spawn(3, 1, "[HouseHandicaps]\nMulti3=1\n").replacen(
        "[Settings]\n",
        "[Settings]\nAIPlayers=1\n",
        1,
    );
    assert!(SpawnRequest::parse(&human_ai).is_err());
}

#[test]
fn single_player_spawn_keeps_its_offline_admission() {
    let SpawnGame::Skirmish(session) = SpawnRequest::parse(SKIRMISH).unwrap().game else {
        panic!("single-player skirmish")
    };
    assert_eq!(session.humans.len(), 1);
    assert_eq!(session.humans[0].raw_slot_index, Some(0));
    let rows: Vec<_> = session
        .opponents
        .iter()
        .map(|ai| ai.raw_slot_index)
        .collect();
    assert_eq!(rows, [1, 2]);
    for append in ["[Relay]".to_owned(), "[Other12]\nName=Remote\n".into()] {
        assert!(SpawnRequest::parse(&format!("{SKIRMISH}\n{append}")).is_err());
    }
    // A start past the eight retail waypoints is admitted.
    let far = SKIRMISH.replacen("Multi2=0\n[Multi1", "Multi2=8\n[Multi1", 1);
    assert!(SpawnRequest::parse(&far).is_ok());
}

/// `[HouseBots]` seats a bot module on a computer player, with its digest
/// from `[HouseBotDigests]` (RFC 0001 6j); the launch carries both, so every
/// network peer's launch names the same bytes. A human's seat, or a bot
/// without its digest, is refused.
#[test]
fn house_bots_seat_a_bot_with_its_digest() {
    let digest = "AB".repeat(32);
    let bots = format!("[HouseBots]\nMulti3=alpha.wasm\n[HouseBotDigests]\nMulti3={digest}\n");
    let request = SpawnRequest::parse(&(SKIRMISH.to_owned() + &bots)).unwrap();
    let SpawnGame::Skirmish(session) = request.game else {
        panic!("expected skirmish")
    };
    assert_eq!(
        session.bot_seats(),
        [BotSeat {
            raw_slot_index: 2,
            file: "alpha.wasm".into(),
            sha256: "ab".repeat(32),
        }]
    );
    let json = serde_json::to_value(&*session).unwrap();
    assert_eq!(json["bot_seats"][0]["file"], "alpha.wasm");
    assert_eq!(
        serde_json::from_value::<SkirmishLaunchSession>(json).unwrap(),
        *session
    );
    let SpawnGame::Skirmish(plain) = SpawnRequest::parse(SKIRMISH).unwrap().game else {
        panic!("expected skirmish")
    };
    assert!(
        serde_json::to_value(&*plain)
            .unwrap()
            .get("bot_seats")
            .is_none()
    );

    let human = bots.replace("Multi3", "Multi1");
    assert!(SpawnRequest::parse(&(SKIRMISH.to_owned() + &human)).is_err());
    let no_digest = "[HouseBots]\nMulti3=alpha.wasm\n";
    assert!(SpawnRequest::parse(&(SKIRMISH.to_owned() + no_digest)).is_err());
    // A key in another case is refused, not read as no bot.
    let lower = bots.replace("Multi3", "multi3");
    assert!(SpawnRequest::parse(&(SKIRMISH.to_owned() + &lower)).is_err());
}
