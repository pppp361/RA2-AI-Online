//! Authored frame-zero launch inputs. Live transport and shell settings never
//! cross this boundary. The admitted session owns rules and source authority.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::ReplayStartOptions;
use crate::rules::personal_rules::PersonalRules;
use crate::rules::rule_policy::BootstrapRuleProfile;
use crate::sim::campaign_carry_over::CampaignCarryOver;
use crate::sim::game_options::GameOptions;
use crate::sim::scenario_bootstrap::{
    AuthoredCampaignStart, MatchLaunchDescriptor, MatchNetworkStart,
};
use crate::sim::scenario_session::{HarnessPermissions, ScenarioSession};
use crate::skirmish_launch::{
    BotSeat, PreFillHouseRoster, SKIRMISH_MAX_SLOT_COUNT, SkirmishAiSlot, SkirmishHumanSlot,
    SkirmishLaunchMode, SkirmishLaunchOptions, SkirmishLaunchSession,
};
use crate::skirmish_modes::MpModeClass;

/// Versioned by its containing `ReplayStartup`. The admitted session stays
/// outside the tagged payload so JSON decodes its integer-keyed maps directly.
#[derive(Debug, Clone)]
pub struct MatchStartBlueprint {
    admitted: ScenarioSession,
    launch: ReplayLaunch,
}

// Only JSON recordings carry a temporary Harness authorization. Keep the
// original top-level fields for normal games, and borrow them when writing.
#[derive(Serialize, Deserialize)]
struct RecordedBlueprint<A, H, L> {
    admitted: A,
    #[serde(skip_serializing_if = "Option::is_none")]
    harness: Option<H>,
    #[serde(flatten)]
    launch: L,
}

impl Serialize for MatchStartBlueprint {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        RecordedBlueprint {
            admitted: &self.admitted,
            harness: self.admitted.harness_permissions_for_replay(),
            launch: &self.launch,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for MatchStartBlueprint {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let fields =
            RecordedBlueprint::<ScenarioSession, HarnessPermissions, ReplayLaunch>::deserialize(
                deserializer,
            )?;
        let mut admitted = fields.admitted;
        if let Some(permissions) = fields.harness {
            admitted
                .restore_replay_harness(permissions)
                .map_err(serde::de::Error::custom)?;
        }
        Ok(Self {
            admitted,
            launch: fields.launch,
        })
    }
}

/// Campaign identifies an authored scripted lockstep match with campaign rules.
/// The `generated` tag is reserved for an accepted random-map startup.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReplayLaunch {
    Skirmish(AuthoredMatchStart),
    Cooperative(AuthoredMatchStart),
    Campaign(CampaignReplayStart),
}

/// Old scripted slot launches retain their original Campaign payload.
/// Authored House launches carry the role roster that built their world.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CampaignReplayStart {
    MapHouses(MapHouseReplayStart),
    Slots(AuthoredMatchStart),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapHouseReplayStart {
    map_houses: AuthoredCampaignStart,
}

#[derive(Clone, Copy)]
pub enum ReplayLaunchInput<'a> {
    Slots(&'a SkirmishLaunchSession),
    MapHouses(&'a AuthoredCampaignStart),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthoredMatchStart {
    mode: MatchMode,
    humans: Vec<SkirmishHumanSlot>,
    local_player_index: usize,
    opponents: Vec<SkirmishAiSlot>,
    constructor_roster: PreFillHouseRoster,
    options: GameOptions,
    teams: Option<u8>,
    quick_coop_starts: bool,
    personal_rules: PersonalRules,
    #[serde(skip_serializing_if = "Option::is_none")]
    campaign_carry_over: Option<CampaignCarryOver>,
    /// The bot seats (RFC 0001 6j): playback reads each file from the Bots
    /// folder and checks its digest, as the launch did. Left out while
    /// empty, so a replay without bots reads as before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    bot_seats: Vec<BotSeat>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MatchMode {
    class: MpModeClass,
    id: i32,
    override_file: String,
    allies_allowed: bool,
    must_ally: bool,
}

impl MatchStartBlueprint {
    pub fn capture(
        launch: ReplayLaunchInput<'_>,
        admitted: &ScenarioSession,
        options: ReplayStartOptions,
    ) -> Result<Self> {
        let launch = match launch {
            ReplayLaunchInput::Slots(launch) => launch,
            ReplayLaunchInput::MapHouses(start) => {
                anyhow::ensure!(
                    !options.quick_coop_starts
                        && options.campaign_carry_over.is_none()
                        && !options.personal_rules.in_effect(),
                    "MapHouses playback does not use stock slot launch options"
                );
                let blueprint = Self {
                    admitted: admitted.clone().with_replay_view(None),
                    launch: ReplayLaunch::Campaign(CampaignReplayStart::MapHouses(
                        MapHouseReplayStart {
                            map_houses: start.clone(),
                        },
                    )),
                };
                blueprint.validate()?;
                return Ok(blueprint);
            }
        };
        let mode = &launch.mode;
        let facts = AuthoredMatchStart {
            mode: MatchMode {
                class: mode.class,
                id: mode.id,
                override_file: mode.override_file.clone(),
                allies_allowed: mode.allies_allowed,
                must_ally: mode.must_ally,
            },
            humans: launch.humans.clone(),
            local_player_index: launch.local_player_index,
            opponents: launch.opponents.clone(),
            constructor_roster: launch.pre_fill_house_roster().into_owned(),
            options: launch.options.to_game_options(launch.ai_player_count),
            teams: launch.options.teams,
            quick_coop_starts: options.quick_coop_starts,
            personal_rules: options.personal_rules,
            campaign_carry_over: options.campaign_carry_over,
            bot_seats: launch.bot_seats().to_vec(),
        };
        let launch = if scripted_lockstep(admitted) {
            ReplayLaunch::Campaign(CampaignReplayStart::Slots(facts))
        } else if mode.class == MpModeClass::Cooperative {
            ReplayLaunch::Cooperative(facts)
        } else {
            ReplayLaunch::Skirmish(facts)
        };
        let blueprint = Self {
            admitted: admitted.clone(),
            launch,
        };
        blueprint.validate()?;
        Ok(blueprint)
    }

    fn slot_facts(&self) -> Option<&AuthoredMatchStart> {
        match self.launch() {
            ReplayLaunch::Skirmish(facts)
            | ReplayLaunch::Cooperative(facts)
            | ReplayLaunch::Campaign(CampaignReplayStart::Slots(facts)) => Some(facts),
            ReplayLaunch::Campaign(CampaignReplayStart::MapHouses(_)) => None,
        }
    }

    pub fn map_houses(&self) -> Option<&AuthoredCampaignStart> {
        match self.launch() {
            ReplayLaunch::Campaign(CampaignReplayStart::MapHouses(start)) => {
                Some(&start.map_houses)
            }
            ReplayLaunch::Skirmish(_)
            | ReplayLaunch::Cooperative(_)
            | ReplayLaunch::Campaign(CampaignReplayStart::Slots(_)) => None,
        }
    }

    pub fn launch(&self) -> &ReplayLaunch {
        &self.launch
    }

    pub fn admitted(&self) -> &ScenarioSession {
        &self.admitted
    }

    pub(super) fn campaign_carry_over(&self) -> Option<&CampaignCarryOver> {
        self.slot_facts()?.campaign_carry_over.as_ref()
    }

    pub fn validate(&self) -> Result<()> {
        if let Some(start) = self.map_houses() {
            start.validate()?;
            anyhow::ensure!(
                self.admitted.execution_topology().is_lockstep()
                    && self.admitted.multiplayer_mode_class().is_none()
                    && self.admitted.campaign_mission_counter() == Some(start.mission_counter())
                    && self.admitted.rule_policy() == start.rule_policy(),
                "MapHouses replay disagrees with admitted campaign startup"
            );
            return Ok(());
        }
        let facts = self
            .slot_facts()
            .context("replay launch has no slot startup")?;
        let scripted = scripted_lockstep(&self.admitted);
        anyhow::ensure!(
            match self.launch() {
                ReplayLaunch::Skirmish(_) =>
                    facts.mode.class != MpModeClass::Cooperative && !scripted,
                ReplayLaunch::Cooperative(_) =>
                    facts.mode.class == MpModeClass::Cooperative && !scripted,
                ReplayLaunch::Campaign(CampaignReplayStart::Slots(_)) => scripted,
                ReplayLaunch::Campaign(CampaignReplayStart::MapHouses(_)) => false,
            } && self.admitted.multiplayer_mode_class() == Some(facts.mode.class),
            "replay launch kind disagrees with its admitted mode"
        );
        anyhow::ensure!(
            facts.campaign_carry_over.is_none()
                || matches!(
                    self.launch(),
                    ReplayLaunch::Cooperative(_) | ReplayLaunch::Campaign(_)
                ) && self.admitted.execution_topology().is_lockstep(),
            "only a Cooperative or scripted lockstep replay can inherit a campaign record"
        );
        anyhow::ensure!(
            facts.local_player_index < facts.humans.len()
                && facts.humans.len() + facts.opponents.len() <= SKIRMISH_MAX_SLOT_COUNT
                && facts.options.ai_players >= 0
                && facts.options.ai_players as usize <= SKIRMISH_MAX_SLOT_COUNT,
            "invalid replay launch seats"
        );
        anyhow::ensure!(
            !facts
                .humans
                .iter()
                .any(|human| human.slot.country_random || human.slot.color_random)
                && !facts.opponents.iter().any(|opponent| {
                    opponent.country_random
                        || opponent.color_random
                        || usize::from(opponent.raw_slot_index) >= SKIRMISH_MAX_SLOT_COUNT
                })
                && facts
                    .opponents
                    .windows(2)
                    .all(|pair| { pair[0].raw_slot_index < pair[1].raw_slot_index }),
            "invalid replay launch choices"
        );
        Ok(())
    }

    pub(super) fn launch_descriptor(
        &self,
        map_file: &str,
        vera_commander_slots: &[u8],
    ) -> Result<MatchLaunchDescriptor> {
        self.validate()?;
        let facts = self
            .slot_facts()
            .context("replay uses the authored House roster rather than player slots")?;
        let mode = SkirmishLaunchMode {
            class: facts.mode.class,
            id: facts.mode.id,
            override_file: facts.mode.override_file.clone(),
            allies_allowed: facts.mode.allies_allowed,
            must_ally: facts.mode.must_ally,
            ui_name_key: String::new(),
            tooltip_key: String::new(),
            map_filter: String::new(),
            random_maps_allowed: false,
        };
        let mut options = SkirmishLaunchOptions::from_game_options(&facts.options);
        options.teams = facts.teams;
        options.harness_assist = self.admitted.harness_assist_enabled();
        options.harness_transfer = self.admitted.harness_transfer_enabled();
        let mut session = SkirmishLaunchSession::from_rows(
            mode,
            Some(map_file.to_owned()),
            facts.humans.clone(),
            facts.local_player_index,
            facts.opponents.clone(),
            options,
        );
        session.ai_player_count = facts.options.ai_players;
        session.previous_vera_slots = session
            .opponents
            .iter()
            .map(|opponent| opponent.raw_slot_index)
            .filter(|slot| !vera_commander_slots.contains(slot))
            .collect();
        session.retain_recorded_house_roster(facts.constructor_roster.clone());
        session
            .set_bot_seats(facts.bot_seats.clone())
            .map_err(anyhow::Error::msg)
            .context("invalid replay bot seats")?;
        let mut launch = MatchLaunchDescriptor::from_resolved(session)
            .map_err(anyhow::Error::msg)
            .context("invalid replay launch")?
            .with_rule_policy(self.admitted.rule_policy())
            .with_control_grants(self.admitted.control_grants().to_vec());
        if facts.quick_coop_starts {
            launch = launch.with_quick_coop_starts();
        }
        launch.set_personal_rules(facts.personal_rules.clone());
        if self.admitted.execution_topology().is_lockstep() {
            launch.set_network_start(MatchNetworkStart {
                max_ahead_frames: self.admitted.network_max_ahead_frames(),
                tournament: self.admitted.wol_tournament(),
                squad_lists: self.admitted.wol_squad_lists().clone(),
            });
        }
        Ok(launch)
    }
}

#[cfg(all(test, tests_sim_snapshot))]
#[test]
fn harness_replay_restores_only_the_recorded_launch_permissions() {
    use crate::sim::control_authority::{ControlGrant, ControlGrantLevel};
    use crate::sim::house_state::HouseState;
    use crate::sim::scenario_session::ScenarioGameMode;
    use crate::sim::world::Simulation;
    use crate::skirmish_launch::{LaunchTeam, battle_session};

    let mut game = battle_session("team.map", &[]);
    game.humans[0].slot.team = LaunchTeam::Team(0);
    let mut guest = game.humans[0].clone();
    guest.name = "Model".into();
    guest.raw_slot_index = Some(1);
    guest.slot.color_index = 1;
    game.humans.push(guest);
    let mut sim = Simulation::new();
    for human in &game.humans {
        let id = sim.intern(&human.name);
        sim.register_house(HouseState::new(id, 0, None, true, 0, 10));
    }
    let session = sim.session_mut_for_test();
    session.set_game_mode(ScenarioGameMode::Lan);
    session.install_multiplayer_house_identity(game.mode.class, Vec::new());
    let round_trip = |sim: &Simulation| {
        let start = MatchStartBlueprint::capture(
            ReplayLaunchInput::Slots(&game),
            sim.session(),
            ReplayStartOptions::default(),
        )
        .unwrap();
        let json = serde_json::to_vec(&start).unwrap();
        serde_json::from_slice::<MatchStartBlueprint>(&json).unwrap()
    };
    let ordinary = round_trip(&sim);
    assert!(
        ordinary
            .admitted()
            .harness_permissions_for_replay()
            .is_none()
    );
    sim.session_mut_for_test()
        .install_harness_permissions(true, true, vec![(1, 0)]);
    sim.install_control_grants(vec![ControlGrant {
        source: 1,
        house: 0,
        level: ControlGrantLevel::FullControl,
    }])
    .unwrap();
    let replay = round_trip(&sim);
    assert!(sim.session().same_harness_permissions(replay.admitted()));
    assert_eq!(
        sim.session().control_grants(),
        replay.admitted().control_grants()
    );
    let launch = replay.launch_descriptor("team.map", &[]).unwrap();
    assert!(launch.session().options.harness_assist && launch.session().options.harness_transfer);
}

fn scripted_lockstep(admitted: &ScenarioSession) -> bool {
    admitted.execution_topology().is_lockstep()
        && admitted.rule_policy().bootstrap() == BootstrapRuleProfile::Campaign
}
