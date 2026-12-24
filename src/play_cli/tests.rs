//! Regression tests for the JSON Lines control module.
//!
//! Most protocol tests use an empty simulation. The entry-order test uses
//! retail rules for garrison and passenger admission.

use std::io::Cursor;

use crate::sim::runtime::SimRuntime;
use crate::sim::world::Simulation;

use super::command::{Order, Request};
use super::observe::Event;
use super::protocol::{self, Outcome};
use super::session::Session;

/// A session over an empty match with one local house.
fn session() -> Session {
    let mut sim = Simulation::new();
    let house = sim.interner_mut_for_test().intern("Player");
    Session::from_runtime(SimRuntime::from_simulation(sim), house, None)
}

/// The events the protocol writes for `input`, read back as JSON objects.
fn events(input: &str) -> (Vec<serde_json::Value>, Outcome) {
    let mut session = session();
    let mut output: Vec<u8> = Vec::new();
    let outcome = protocol::run(&mut session, Cursor::new(input.as_bytes()), &mut output)
        .expect("the protocol loop runs");
    let text = String::from_utf8(output).expect("the protocol writes UTF-8");
    let events = text
        .lines()
        .map(|line| serde_json::from_str(line).expect("every line is a JSON object"))
        .collect();
    (events, outcome)
}

#[test]
fn every_request_line_answers_one_event() {
    let (events, outcome) = events("{\"cmd\":\"state\"}\n{\"cmd\":\"quit\"}\n");
    assert_eq!(events.len(), 2, "one event per request line");
    assert_eq!(events[0]["event"], "state");
    assert_eq!(events[1]["event"], "finished");
    assert_eq!(events[1]["reason"], "quit");
    assert_eq!(outcome, Outcome::Finished);
}

#[test]
fn request_limit_counts_the_newline() {
    let quit = r#"{"cmd":"quit"}"#;
    let padding = " ".repeat(protocol::MAX_LINE_BYTES - quit.len() - 1);
    let (accepted, outcome) = events(&format!("{quit}{padding}\n"));
    assert_eq!(outcome, Outcome::Finished);
    assert_eq!(accepted[0]["reason"], "quit");

    let (refused, outcome) = events(&format!("{quit}{padding} \n{quit}\n"));
    assert!(matches!(outcome, Outcome::Failed(_)));
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0]["fatal"], true);
}

#[test]
fn a_blank_line_is_not_a_request() {
    let (events, _) = events("\n   \n{\"cmd\":\"quit\"}\n");
    assert_eq!(events.len(), 1, "blank lines carry no request");
    assert_eq!(events[0]["event"], "finished");
}

#[test]
fn a_malformed_line_answers_an_error_and_the_match_goes_on() {
    let (events, outcome) = events("{\"cmd\":\"nope\"\n{\"cmd\":\"quit\"}\n");
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["event"], "error");
    assert_eq!(events[0]["fatal"], false, "a bad request is not fatal");
    assert_eq!(events[1]["event"], "finished");
    assert_eq!(outcome, Outcome::Finished);
}

#[test]
fn the_end_of_the_input_finishes_the_match() {
    let (events, outcome) = events("");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["event"], "finished");
    assert_eq!(events[0]["reason"], "eof");
    assert_eq!(outcome, Outcome::Finished);
}

#[test]
fn a_quit_ends_the_loop_before_the_next_request() {
    let (events, _) = events("{\"cmd\":\"quit\"}\n{\"cmd\":\"state\"}\n");
    assert_eq!(events.len(), 1, "the loop stops at the finished match");
    assert_eq!(events[0]["event"], "finished");
}

#[test]
fn an_order_for_an_unknown_object_is_refused() {
    let mut session = session();
    let event = session.handle(Request::Order {
        order: Order::Move {
            unit: 4242,
            x: 0,
            y: 0,
        },
    });
    match event {
        Event::Error { message, fatal } => {
            assert!(!fatal);
            assert!(
                message.contains("4242"),
                "the refusal names the object: {message}"
            );
        }
        other => panic!("a move for an absent unit must not be queued: {other:?}"),
    }
}

#[test]
fn a_rally_order_needs_a_producer() {
    let mut session = session();
    let event = session.handle(Request::Order {
        order: Order::Rally {
            x: 0,
            y: 0,
            producers: Vec::new(),
        },
    });
    match event {
        Event::Error { message, .. } => {
            assert!(
                message.contains("producer"),
                "the refusal explains why: {message}"
            );
        }
        other => panic!("a rally order without a producer must not be queued: {other:?}"),
    }
}

#[test]
fn a_step_beyond_the_limit_is_refused() {
    let mut session = session();
    let event = session.handle(Request::Tick { ticks: 0 });
    match event {
        Event::Error { message, .. } => {
            assert!(
                message.contains("ticks"),
                "the refusal explains why: {message}"
            );
        }
        other => panic!("a step of no ticks must not be taken: {other:?}"),
    }
}

#[test]
fn place_mobile_rejects_building_and_defense_categories() {
    use crate::sim::production::ProductionCategory;

    let mut session = session();
    for category in [ProductionCategory::Building, ProductionCategory::Defense] {
        let event = session.handle(Request::Order {
            order: Order::PlaceMobile { category },
        });
        match event {
            Event::Error { message, fatal } => {
                assert!(!fatal);
                assert!(
                    message.contains("place_mobile"),
                    "the refusal explains place_mobile category limits: {message}"
                );
            }
            other => panic!("place_mobile must reject {category:?}: {other:?}"),
        }
    }
}

#[test]
fn attack_rejects_limbo_and_shrouded_targets() {
    use crate::sim::game_entity::GameEntity;

    let mut sim = Simulation::new();
    let player = sim.interner_mut_for_test().intern("Player");
    let enemy = sim.interner_mut_for_test().intern("Enemy");
    let tank_type = sim.interner_mut_for_test().intern("MTNK");

    let mut actor = GameEntity::test_default(1, "MTNK", "Player", 4, 4);
    actor.set_owner_for_test(player);
    actor.set_type_ref_for_test(tank_type);
    actor.lifecycle.set_object_alive_for_test(true);
    actor.lifecycle.set_in_limbo_for_test(false);
    sim.entities_mut_for_test().insert(actor);

    let mut limbo_target = GameEntity::test_default(2, "MTNK", "Enemy", 5, 5);
    limbo_target.set_owner_for_test(enemy);
    limbo_target.set_type_ref_for_test(tank_type);
    limbo_target.lifecycle.set_in_limbo_for_test(true);
    sim.entities_mut_for_test().insert(limbo_target);

    let mut shrouded_target = GameEntity::test_default(3, "MTNK", "Enemy", 6, 6);
    shrouded_target.set_owner_for_test(enemy);
    shrouded_target.set_type_ref_for_test(tank_type);
    shrouded_target.lifecycle.set_in_limbo_for_test(false);
    sim.entities_mut_for_test().insert(shrouded_target);

    let mut session = Session::from_runtime(SimRuntime::from_simulation(sim), player, None);
    for target in [2, 3] {
        let event = session.handle(Request::Order {
            order: Order::Attack { unit: 1, target },
        });
        match event {
            Event::Error { message, fatal } => {
                assert!(!fatal);
                assert!(
                    message.contains(&target.to_string()),
                    "refusal names non-visible/limbo target {target}: {message}"
                );
            }
            other => panic!("attack must refuse target {target}: {other:?}"),
        }
    }
}

fn live_pair() -> (SimRuntime, super::LivePlayer) {
    use crate::sim::game_entity::GameEntity;

    let mut sim = Simulation::new();
    let player = sim.interner_mut_for_test().intern("Player");
    let enemy = sim.interner_mut_for_test().intern("Enemy");
    let tank = sim.interner_mut_for_test().intern("MTNK");
    sim.session_mut_for_test()
        .install_current_house(Some(player));
    *sim.fog_mut_for_test() = crate::sim::vision::FogState::new(12, 12);
    sim.fog_mut_for_test().reveal_all_for_owner(player);
    for (id, name, owner, x) in [(42, "Player", player, 4), (77, "Enemy", enemy, 6)] {
        let mut unit = GameEntity::test_default(id, "MTNK", name, x, 5);
        unit.set_owner_for_test(owner);
        unit.set_type_ref_for_test(tank);
        unit.lifecycle.set_object_alive_for_test(true);
        unit.lifecycle.set_in_limbo_for_test(false);
        sim.entities_mut_for_test().insert(unit);
    }
    (
        SimRuntime::from_simulation(sim),
        super::LivePlayer::new(player),
    )
}

#[test]
fn live_orders_use_player_ids_and_never_step_the_match() {
    use crate::sim::command::Command;
    let (mut rt, mut agent) = live_pair();
    let observed = agent
        .handle(&mut rt, r#"{"cmd":"state"}"#, |_, _| unreachable!())
        .unwrap();
    let state = &observed["observation"];
    assert!(state.get("state_hash").is_none());
    let id = state["units"][0]["id"].as_u64().unwrap();
    assert_ne!(id, 42);
    let line = serde_json::json!({"cmd":"orders","orders":[
        {"action":"stop","unit":42},
        {"action":"stop","unit":id}
    ]});
    let mut sent = Vec::new();
    let reply = agent
        .handle(&mut rt, &line.to_string(), |_, cmd| {
            sent.push(cmd);
            Ok(())
        })
        .unwrap();
    assert_eq!(reply["results"][0]["queued"], false);
    assert_eq!(reply["results"][1]["queued"], true);
    assert!(matches!(sent.as_slice(), [Command::Stop { entity_id: 42 }]));
    assert!(
        agent
            .handle(
                &mut rt,
                r#"{"cmd":"tick","ticks":1}"#,
                |_, _| unreachable!()
            )
            .is_err()
    );
    assert_eq!(
        rt.simulation.session().tick(),
        state["tick"].as_u64().unwrap()
    );
}

#[test]
fn live_garrison_and_transport_resolve_distinct_clicks() {
    use super::LivePlayer;
    use crate::sim::combat::TargetKind;
    use crate::sim::command::Command;
    use crate::sim::house_state::{HouseState, resolve_multiplay_passive};
    use crate::sim::mission::MissionType;
    use crate::sim::scenario_session::ScenarioGameMode;

    let Some(retail) =
        vera20k_map::rules::retail_ini_fixture::retail_battle_rules_for_map("XMP03T4.MAP")
    else {
        return;
    };
    let rules = retail.rules;
    let mut sim = crate::sim::arena_fixture::rival_arena(&rules, 42);
    sim.intern_rule_type_ids(&rules);
    sim.resolve_type_handles(&rules);
    let owner = sim.intern("Americans");
    let neutral = sim.intern("Neutral");
    let mut house = HouseState::new(neutral, 2, Some(neutral), false, 0, 10);
    house.set_multiplay_passive_for_test(resolve_multiplay_passive(&rules, Some("Neutral")));
    sim.houses_mut_for_test().register(house);
    sim.session_mut_for_test()
        .set_current_house_for_test(Some(owner));
    sim.session_mut_for_test()
        .set_game_mode(ScenarioGameMode::Lan);
    *sim.fog_mut_for_test() = crate::sim::vision::FogState::new(32, 32);
    sim.fog_mut_for_test().reveal_all_for_owner(owner);
    let gi = sim
        .spawn_object("E1", "Americans", 12, 14, 0, &rules)
        .unwrap();
    let ifv = sim
        .spawn_object("FV", "Americans", 12, 18, 0, &rules)
        .unwrap();
    let building = sim
        .spawn_object("CAHSE01", "Neutral", 16, 14, 0, &rules)
        .unwrap();
    let mut rt = SimRuntime::from_simulation(sim);
    rt.resources_mut().rules = rules;
    let mut player = LivePlayer::new(owner);
    let state = player.observe(&rt);
    let object = |code: &str| {
        state
            .units
            .iter()
            .chain(&state.contacts)
            .find(|obj| obj.type_name == code)
            .unwrap()
    };
    let unit = object("E1").id;
    let vehicle = object("FV").id;
    let target = object("CAHSE01").id;
    assert!(object("CAHSE01").garrison_capacity.is_some());
    assert_eq!(object("CAHSE01").occupants, None);
    assert_eq!(object("FV").passenger_count, Some(0));
    let line = serde_json::json!({"cmd":"orders","orders":[
        {"action":"enter_building","unit":unit,"target":vehicle},
        {"action":"enter_vehicle","unit":unit,"target":target},
        {"action":"enter_building","unit":unit,"target":target},
        {"action":"enter_vehicle","unit":unit,"target":vehicle}
    ]});
    let mut commands = Vec::new();
    let reply = player
        .handle(&mut rt, &line.to_string(), |_, cmd| {
            commands.push(cmd);
            Ok(())
        })
        .unwrap();
    let results = reply["results"].as_array().unwrap();
    assert_eq!(
        results
            .iter()
            .map(|r| r["queued"] == true)
            .collect::<Vec<_>>(),
        [false, false, true, true],
        "{reply}"
    );
    assert_eq!(
        commands,
        [
            Command::CaptureBuilding {
                engineer_id: gi,
                target_building_id: building
            },
            Command::clicked_mission(gi, MissionType::Enter, TargetKind::Entity(ifv)),
        ]
    );
}

#[test]
fn live_batch_limits_only_charge_accepted_input_and_never_block_state() {
    let (mut rt, _) = live_pair();
    let house = rt.simulation.session().current_house().unwrap();
    let mut agent = super::LivePlayer::with_limits(house, 1, 15);
    let id = agent.observe(&rt).units[0].id;
    let order = serde_json::json!({"action":"stop","unit":id});
    let two = serde_json::json!({"cmd":"orders","orders":[order,order]}).to_string();
    let one = serde_json::json!({"cmd":"orders","orders":[order]}).to_string();
    assert!(agent.handle(&mut rt, &two, |_, _| unreachable!()).is_err());
    let _ = agent
        .handle(&mut rt, &one, |_, _| Err("queue full".into()))
        .unwrap();
    let queued = agent.handle(&mut rt, &one, |_, _| Ok(())).unwrap();
    let next = queued["next_order_tick"].as_u64().unwrap();
    assert_eq!(next, rt.simulation.session().tick() + 15);
    rt.simulation
        .session_mut_for_test()
        .set_tick_for_test(next - 1);
    assert!(agent.handle(&mut rt, &one, |_, _| unreachable!()).is_err());
    assert!(
        agent
            .handle(&mut rt, r#"{"cmd":"state"}"#, |_, _| unreachable!())
            .is_ok()
    );
    rt.simulation.session_mut_for_test().set_tick_for_test(next);
    assert!(agent.handle(&mut rt, &one, |_, _| Ok(())).is_ok());
}

#[test]
fn live_targeted_orders_recheck_sight_and_a_lost_contact_gets_a_fresh_alias() {
    let (mut rt, mut agent) = live_pair();
    let view = agent.observe(&rt);
    let target = view.contacts[0].id;
    let player = rt.simulation.session().current_house().unwrap();
    rt.simulation
        .fog_mut_for_test()
        .set_object_fogged_for_test(player, 77, true);
    for action in ["attack", "enter_building", "enter_vehicle"] {
        let line = serde_json::json!({"cmd":"order","order":{
            "action":action, "unit":view.units[0].id, "target":target
        }});
        let error = agent
            .handle(&mut rt, &line.to_string(), |_, _| unreachable!())
            .unwrap_err();
        assert_eq!(
            error,
            format!("object {target} is not a visible living object")
        );
    }
    assert!(agent.observe(&rt).contacts.is_empty());
    rt.simulation
        .fog_mut_for_test()
        .set_object_fogged_for_test(player, 77, false);
    assert_ne!(agent.observe(&rt).contacts[0].id, target);
}

#[test]
fn live_contacts_hide_cloaks_and_undetected_disguises_on_visible_ground() {
    use crate::sim::cloak_disguise::{CloakRuntime, DisguiseRuntime};

    let (mut rt, mut agent) = live_pair();
    assert_eq!(agent.observe(&rt).contacts.len(), 1);
    let player = rt.simulation.session().current_house().unwrap();
    let mut cloak = CloakRuntime::new(0);
    cloak.set_state_for_test(2);
    rt.simulation
        .entity_mut_for_test(77)
        .unwrap()
        .install_cloak(Some(Box::new(cloak)));
    assert!(agent.observe(&rt).contacts.is_empty());

    let target = rt.simulation.entity_mut_for_test(77).unwrap();
    target.install_cloak(None);
    let disguise = target
        .seldom
        .disguise
        .get_or_insert_with(|| DisguiseRuntime::new(0));
    disguise.acquire(0, None, Some(player));
    assert!(agent.observe(&rt).contacts.is_empty());
}
