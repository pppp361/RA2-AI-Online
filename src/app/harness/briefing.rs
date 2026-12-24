//! Public participant identities and the live player's power panel.
//! Derive both from the same launch, sidebar and HUD owners as the window.
use crate::rules::color_scheme::hsv_to_rgb;
use crate::sim::intern::InternedId;
use crate::sim::runtime::SimRuntime;
use crate::sim::scenario_bootstrap::normalized_launch_slots;
use crate::sim::superweapon::{ares_timer_visible, super_timer_views, superweapon_views_for_owner};
use crate::skirmish_launch::{
    LaunchStartPosition, LaunchTeam, SkirmishLaunchSession, computer_house_name,
};
use crate::util::fixed_math::RA2_LOGIC_FRAMES_PER_SECOND;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Roster {
    pub rows: Value,
    pub owners: BTreeMap<u16, InternedId>,
}

impl Roster {
    pub fn permissions(&self, rt: &SimRuntime, issuer: InternedId) -> Value {
        let sim = &rt.simulation;
        let assist = self
            .owners
            .get(&1)
            .is_some_and(|&host| sim.can_harness_assist(issuer, host));
        let recipients: Vec<_> = self
            .owners
            .iter()
            .filter_map(|(&seat, &id)| sim.can_harness_transfer_to(issuer, id).then_some(seat))
            .collect();
        json!({"assist_human": assist, "transfer_to": recipients})
    }
}

/// The simulation sorts human houses by colour. Only the launch's original
/// rows identify the seats the host actually clicked, including gaps and AI.
pub(super) fn players(rt: &SimRuntime, launch: &SkirmishLaunchSession, full_map: bool) -> Roster {
    let sim = &rt.simulation;
    let rules = &rt.resources.rules;
    let names = sim.interner();
    let local = sim.session().current_house();
    let mut rows = Vec::new();
    let mut owners = BTreeMap::new();
    for slot in normalized_launch_slots(launch) {
        let Some(id) = names.get(&slot.owner_name) else {
            continue;
        };
        let Some(house) = sim.houses().get(&id) else {
            continue;
        };
        let relation = if local == Some(id) {
            "own"
        } else if local.is_some_and(|viewer| sim.house_alliances().is_allied(names, viewer, id)) {
            "ally"
        } else {
            "enemy"
        };
        let country = house.country().map(|v| names.resolve(v));
        let index = rules
            .skirmish_colors()
            .entry_for_priority(i32::from(slot.color_index));
        let scheme = rules.color_schemes.get(index);
        let team = match slot.team {
            LaunchTeam::Team(n) => b'A'.checked_add(n).map(char::from),
            LaunchTeam::None => None,
        };
        // A lobby position is public. Never infer a hidden random enemy start
        // from a private house centre or its unseen units.
        let start = match slot.start_position {
            LaunchStartPosition::Position(n) => Some(u32::from(n) + 1),
            LaunchStartPosition::Auto if full_map || relation != "enemy" => {
                house.base_center().and_then(|p| {
                    sim.session()
                        .mp_start_waypoints()
                        .iter()
                        .find_map(|(&n, &xy)| (p == xy).then(|| n.saturating_add(1)))
                })
            }
            _ => None,
        };
        let mut push = |raw: u8, controller: &str, name: &str| {
            let seat = u16::from(raw) + 1;
            owners.insert(seat, id);
            rows.push((
                seat,
                json!({
                    "seat":seat,"owner":slot.owner_name,"name":name,"relation":relation,
                    "controller":controller,"team":team,"start_position":start,
                    "country_code":country,"color_index":slot.color_index,
                    "color_scheme":scheme.map(|c|c.name.as_str()),
                    "rgb":scheme.map(|c|hsv_to_rgb(c.hsv))
                }),
            ));
        };
        if slot.is_human {
            for control in &slot.controllers {
                let i = control.human_index;
                if let Some(human) = launch.humans.get(i) {
                    push(
                        human.house_source_order(i),
                        if i == 0 { "human" } else { "model" },
                        &human.name,
                    );
                }
            }
        } else if let Some((_, ai)) = launch
            .opponents
            .iter()
            .enumerate()
            .find(|(i, _)| computer_house_name(*i) == slot.owner_name)
        {
            push(ai.raw_slot_index, "computer", &slot.owner_name);
        }
    }
    rows.sort_by_key(|(seat, _)| *seat);
    Roster {
        rows: Value::Array(rows.into_iter().map(|(_, row)| row).collect()),
        owners,
    }
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Query {
    SuperWeapons {
        #[serde(default)]
        include_catalog: bool,
    },
}

fn countdown(row: &mut Value, remaining: i32, total: i32) {
    let remaining = remaining.max(0);
    // Same whole game seconds as the HUD. Only the engine decides readiness.
    let seconds = remaining / RA2_LOGIC_FRAMES_PER_SECOND as i32;
    row["remaining_frames"] = json!(remaining);
    row["remaining_seconds"] = json!(seconds);
    row["recharge_frames"] = json!(total);
}

/// Join the sidebar's fire eligibility with the instance's exact charge timer.
/// A public HUD timer is separate from private, player-owned support powers.
fn powers(rt: &SimRuntime, owner: InternedId, include_catalog: bool) -> Value {
    let sim = &rt.simulation;
    let names = sim.interner();
    let rules = &rt.resources.rules;
    let frame = sim.session().binary_frame();
    let mut active = Vec::new();
    if let Some(instances) = sim.super_weapons().get(&owner) {
        for view in superweapon_views_for_owner(sim, rules, &owner) {
            let code = names.resolve(view.type_id);
            let Some(sw) = rules.super_weapon(code) else {
                continue;
            };
            let Some(instance) = instances.get(&view.type_id) else {
                continue;
            };
            let mut row = json!({
                "type_name":code,"ui_name":sw.ui_name,"action":sw.action,
                "ready":view.is_ready,"on_hold":instance.is_suspended(),
                "ready_shots":view.ready_shots,"one_time":instance.is_one_time(),
                "can_fire":view.can_fire && view.can_afford && !view.constraints_blocked
                    && view.ares_refusal.is_none(),
                "can_afford":view.can_afford,"constraints_blocked":view.constraints_blocked,
                "sidebar_visible":view.ares_show_cameo
            });
            countdown(
                &mut row,
                instance.charge_remaining(frame as i32),
                instance.recharge_time(sw),
            );
            if view.building_shots.len() > 1 {
                row["charges"] = json!(view.building_shots.iter().map(|shot|
                    json!({"ready":shot.is_ready,"remaining_frames":shot.frames_left.max(0)}))
                    .collect::<Vec<_>>());
            }
            active.push(row);
        }
    }
    let mut timers = Vec::new();
    for view in super_timer_views(sim, rules) {
        if rules.ares_form()
            && !ares_timer_visible(names, sim.session(), sim.house_alliances(), rules, view)
        {
            continue;
        }
        let code = names.resolve(view.sw_type());
        let mut row = json!({"owner":names.resolve(view.owner()),"type_name":code,
            "ui_name":rules.super_weapon(code).and_then(|sw|sw.ui_name.as_deref()),
            "on_hold":view.on_hold(),"ready":view.is_ready()});
        countdown(&mut row, view.frames_left(), view.recharge_frames());
        timers.push(row);
    }
    let mut panel = json!({"super_weapons":active,"public_super_timers":timers});
    if include_catalog {
        let mut catalog: Vec<_> = rules.super_weapons.values().collect();
        catalog.sort_by_key(|sw| &sw.id);
        panel["catalog"] = json!(
            catalog
                .into_iter()
                .map(|sw| json!({
                    "type_name":sw.id,"ui_name":sw.ui_name,"action":sw.action,
                    "base_recharge_frames":sw.recharge_time_frames
                }))
                .collect::<Vec<_>>()
        );
    }
    panel
}

pub(super) fn observation(rt: &SimRuntime, owner: InternedId, observation: &mut Value) {
    if let (Some(fields), Value::Object(panel)) =
        (observation.as_object_mut(), powers(rt, owner, false))
    {
        fields.extend(panel);
    }
}

pub(super) fn query(
    rt: &SimRuntime,
    owner: InternedId,
    Query::SuperWeapons { include_catalog }: Query,
) -> Value {
    let mut data = powers(rt, owner, include_catalog);
    data["event"] = json!("super_weapons");
    data["tick"] = json!(rt.simulation.session().tick());
    data["binary_frame"] = json!(rt.simulation.session().binary_frame());
    data
}
