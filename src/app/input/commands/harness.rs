//! The local agent occupies a human slot. Never accept raw records or a sender
//! from the wire. The network queue requires encoded EventClass records.

use super::{
    Command, CommandEnvelope, encode_ordinary_local_command, ordinary_cell_move_goal_with,
};
use crate::app::input::context_order::{OrderModifier, hovered_entry_action};
use crate::app::input::entity_pick::hover_object_by_id;
use crate::map::entities::EntityCategory;
use crate::sim::combat::TargetKind;
use crate::sim::command::{CommandRecord, TargetHouseRecord};
use crate::sim::intern::InternedId;
use crate::sim::mission::MissionType;
use crate::sim::production::{
    BuildDisabledReason, BuildingPlacementError, ProductionCategory, ProductionSelection,
    build_options_for_types, placement_preview_for_owner_with_overlays, ready_cameo_factory,
};
use crate::sim::runtime::SimRuntime;
use crate::sim::world::EntryClickAction;

/// Construction Yard ground click (0x004436F0). Require both archive and
/// conversion, then admit them atomically. A failed move must never sell a yard.
pub fn repack_harness_mcv(
    rt: &mut SimRuntime,
    owner: InternedId,
    id: u64,
    cell: (u16, u16),
) -> Result<(), String> {
    let sim = &mut rt.simulation;
    let rules = &rt.resources.rules;
    let control = sim.control_projection();
    let issuer = control.local_command_house().ok_or("No local player.")?;
    let session = sim.session();
    if !session.execution_topology().is_lockstep()
        || session.watcher()
        || session.input_locked()
        || (issuer != owner && !sim.can_harness_assist(issuer, owner))
    {
        return Err("No control of this base.".into());
    }
    let yard = sim
        .entities()
        .get(id)
        .filter(|e| {
            e.owner() == owner
                && e.is_active()
                && e.is_alive()
                && !e.in_limbo()
                && sim
                    .interner()
                    .object_type(e.type_ref(), rules)
                    .is_some_and(|t| t.construction_yard && t.undeploys_into.is_some())
        })
        .ok_or("Select a live construction yard of this base.")?;
    if !sim.can_redeploy_construction_yard_from_input(yard, Some(&control)) {
        return Err("Cannot repack this yard. Check MCV Repacks and the yard's condition.".into());
    }
    if sim
        .resolved_terrain()
        .and_then(|m| m.cell(cell.0, cell.1))
        .is_none_or(|c| c.outside_playfield)
    {
        return Err("Move target outside the playfield.".into());
    }
    let (orders, _) = crate::app::input::context_order::building_cell_orders(
        sim,
        rules,
        &[id],
        owner,
        cell,
        false,
        false,
    );
    if !matches!(orders.as_slice(),[Command::SetRally{..}, Command::SellBuilding{entity_id}] if *entity_id==id)
    {
        return Err("No valid repack route. Choose reachable clear land. Nothing issued.".into());
    }
    let tick = session.tick();
    let batch = orders
        .into_iter()
        .map(|cmd| encode_ordinary_local_command(sim, CommandEnvelope::new(issuer, tick, cmd)))
        .collect::<Option<Vec<_>>>()
        .ok_or("Cannot encode the repack click.")?;
    if !sim.issue_local_commands(batch) {
        return Err("Local command queue refused the repack click.".into());
    }
    Ok(())
}

/// Submit one order against the live world, after the controller has resolved
/// its player-visible object handles. Success only acknowledges local admission.
pub fn issue_harness_order(rt: &mut SimRuntime, payload: Command) -> Result<(), String> {
    let owner = rt
        .simulation
        .control_projection()
        .local_command_house()
        .ok_or("no active local player")?;
    issue_harness_order_for(rt, owner, payload)
}

/// The selected base scopes both actor selection and economic orders. It never
/// changes the local issuer, whose seat remains the source in the event header.
pub fn issue_harness_order_for(
    rt: &mut SimRuntime,
    owner: InternedId,
    payload: Command,
) -> Result<(), String> {
    let sim = &mut rt.simulation;
    let rules = &rt.resources.rules;
    let session = sim.session();
    if !session.execution_topology().is_lockstep() || session.watcher() || session.input_locked() {
        return Err("this session cannot accept network orders".into());
    }
    let control = sim.control_projection();
    let issuer = control
        .local_command_house()
        .filter(|id| {
            sim.houses().get(id).is_some_and(|house| {
                house.is_human()
                    && !house.is_defeated()
                    && !house.has_lost()
                    && !house.has_won()
                    && !house.is_to_die()
                    && !house.left_game()
            })
        })
        .ok_or("no active local player")?;
    if owner != issuer && !sim.can_harness_assist(issuer, owner) {
        return Err("no permission to command this base".into());
    }
    let own_actor = |id| {
        sim.entities().get(id).is_some_and(|unit| {
            unit.owner() == owner && unit.is_alive() && unit.is_active() && !unit.in_limbo()
        })
    };
    // Shared control may permit other actors too. Keep each order within
    // the selected base and never accept a pre-encoded event from a tool.
    let allowed = match &payload {
        Command::Move { entity_id, .. }
        | Command::Stop { entity_id }
        | Command::AttackMove { entity_id, .. }
        | Command::Guard { entity_id, .. }
        | Command::DeployMcv { entity_id }
        | Command::SellBuilding { entity_id }
        | Command::ToggleRepair { entity_id } => own_actor(*entity_id),
        Command::Attack { attacker_id, .. } | Command::ForceAttackCell { attacker_id, .. } => {
            own_actor(*attacker_id)
        }
        Command::CaptureBuilding { engineer_id, .. } => own_actor(*engineer_id),
        // Only Foot ClickedAction 0x004D74E0 case 3, with no attack target.
        // Arbitrary MegaMission records remain unavailable to the agent.
        Command::MegaMission {
            entity_id,
            mission: MissionType::Enter,
            target: None,
            destination: Some(TargetKind::Entity(_)),
        } => own_actor(*entity_id),
        Command::UnloadPassengers { transport_id } => own_actor(*transport_id),
        Command::SetRally { producer_ids, .. } => {
            !producer_ids.is_empty() && producer_ids.iter().copied().all(own_actor)
        }
        Command::QueueProduction { .. }
        | Command::CancelProductionByType { .. }
        | Command::PlaceReadyBuilding { .. }
        | Command::PlaceProducedMobile { .. }
        | Command::LaunchSuperWeapon { .. } => true,
        _ => return Err("unsupported player order".into()),
    };
    if !allowed {
        return Err("order requires active actors of the selected base".into());
    }
    let name = sim.interner().try_resolve(owner).ok_or("unknown base")?;
    // The ordinary encoder assumes a legal sidebar click. A tool can instead
    // name any type, so ask the same live strip and placement owners first.
    match &payload {
        Command::MegaMission {
            entity_id,
            destination: Some(TargetKind::Entity(id)),
            ..
        } => {
            let hover = hover_object_by_id(sim, *id, name)
                .and_then(|object| object.techno())
                .filter(|_| {
                    sim.entities().get(*id).is_some_and(|target| {
                        matches!(
                            target.category(),
                            EntityCategory::Unit | EntityCategory::Aircraft
                        ) && target.is_alive()
                            && target.is_active()
                            && !target.in_limbo()
                    })
                })
                .ok_or("Choose a live transport.")?;
            if !sim.local_techno_controllable_with(&control, *entity_id, rules)
                || hovered_entry_action(
                    sim,
                    &control,
                    rules,
                    *entity_id,
                    &hover,
                    OrderModifier::Normal,
                    false,
                    Some(rules.overlay_registry()),
                ) != Some(EntryClickAction::Enter)
            {
                return Err(
                    "Choose a stationary friendly transport with room for this unit.".into(),
                );
            }
        }
        Command::QueueProduction { type_id } => {
            let option = build_options_for_types(sim, rules, name, [*type_id])
                .pop()
                .ok_or("unknown production type")?;
            if !option.enabled || option.at_build_limit {
                let reason = match option.reason {
                    Some(BuildDisabledReason::CannotBuild) => {
                        "prerequisites, faction or match rules"
                    }
                    Some(BuildDisabledReason::NoFactory) => "no eligible factory",
                    Some(BuildDisabledReason::NoReadyFactory) => "no ready factory",
                    Some(BuildDisabledReason::AtBuildLimit) | None => "build limit reached",
                };
                return Err(format!(
                    "Cannot build {} ({reason}). Check build_options.",
                    sim.interner().resolve(*type_id)
                ));
            }
        }
        Command::PlaceReadyBuilding { type_id, rx, ry } => {
            // The preview checks the exact completed item of this house as
            // well as the footprint. Do not identify a hidden blocker.
            let preview = placement_preview_for_owner_with_overlays(
                sim,
                rules,
                name,
                sim.interner().resolve(*type_id),
                *rx,
                *ry,
                Some(rules.overlay_registry()),
            )
            .ok_or("building preview unavailable")?;
            if !preview.valid {
                return Err(if matches!(preview.reason, Some(BuildingPlacementError::NotReady)) {
                    "No completed building of this type. Check state or wait for production_ready."
                } else {
                    "Invalid building location. Check find_placement."
                }.into());
            }
        }
        _ => {}
    }
    let sender = sim
        .interner()
        .try_resolve(issuer)
        .ok_or("unknown local player")?;
    let mut payload = super::rules_command_payload(sim, rules, sender, payload)
        .ok_or("player order refused by the game")?;
    let tick = session.tick();
    if let Command::Move {
        entity_id,
        target_rx,
        target_ry,
    } = &mut payload
    {
        // Resolve the clicked Cell using the selected base's observed shroud.
        (*target_rx, *target_ry) = ordinary_cell_move_goal_with(
            sim,
            &control,
            rules,
            owner,
            *entity_id,
            (*target_rx, *target_ry),
            false,
        )
        .ok_or("no valid move destination")?;
    }
    // Economic records lack actor IDs. Without an explicit target the game
    // would take production, funds and superweapons from the issuing player.
    let economic = |record: CommandRecord| -> Result<CommandEnvelope, &'static str> {
        let record = if owner == issuer {
            record
        } else {
            let target = sim
                .houses()
                .index_of(owner)
                .and_then(|index| u8::try_from(index).ok())
                .ok_or("unknown base slot")?;
            TargetHouseRecord::encode(target, &record).ok_or("cannot target this economic order")?
        };
        Ok(CommandEnvelope::synchronized(record, tick))
    };
    let order = match payload {
        // The allowlist above ensures only rules_command_payload can supply this.
        Command::SynchronizedRecord { record } => economic(record)?,
        // The D key (0x00730D15) uses Event9, distinct from self-click Unload.
        Command::DeployMcv { entity_id } => CommandEnvelope::synchronized(
            sim.encode_deploy_record(issuer, entity_id)
                .ok_or("cannot encode deployment")?,
            tick,
        ),
        Command::PlaceProducedMobile { category } => {
            if matches!(
                category,
                ProductionCategory::Building | ProductionCategory::Defense
            ) {
                return Err("use place for buildings".into());
            }
            let held = sim
                .production()
                .factories()
                .view(owner, category)
                .and_then(|view| view.complete_object())
                .ok_or("no completed unit")?;
            let id = held.entity_id.ok_or("missing completed unit")?;
            if !sim
                .entities()
                .get(id)
                .is_some_and(|unit| unit.owner() == owner)
                || ready_cameo_factory(sim, rules, id).flatten().is_none()
            {
                return Err("no local factory can deliver this unit".into());
            }
            // Select6AB3D9..6AB459: a manual ready cameo retains type RTTI and Naval.
            let kind = sim
                .interner()
                .object_type_in_category(held.type_id, category.object_category(), rules)
                .ok_or("unknown completed unit type")?;
            let mut selection =
                ProductionSelection::for_type(rules, kind).ok_or("no production selection")?;
            selection.type_index = -1;
            economic(
                sim.encode_place_record(issuer, selection, (0, 0))
                    .ok_or("cannot encode unit delivery")?,
            )?
        }
        payload => encode_ordinary_local_command(sim, CommandEnvelope::new(issuer, tick, payload))
            .ok_or("cannot encode player order")?,
    };
    // SetRally is expanded atomically to one native ARCHIVE per producer by
    // prepare_local_command. Every other accepted payload must already be encoded.
    if !matches!(
        order.payload,
        Command::SynchronizedRecord { .. } | Command::SetRally { .. }
    ) {
        return Err("order has no synchronized encoding".into());
    }
    if !sim.issue_local_command(order) {
        return Err("local command queue refused the order".into());
    }
    Ok(())
}
