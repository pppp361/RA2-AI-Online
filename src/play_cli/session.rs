//! Own the CLI's match and adapt requests to the headless engine APIs.

use std::path::PathBuf;

use crate::headless_scenario;
use crate::map::entities::EntityCategory;
use crate::rules::object_type::ObjectCategory;
use crate::sim::command::{Command, CommandEnvelope};
use crate::sim::house_state::HouseOutcomeKind;
use crate::sim::intern::InternedId;
use crate::sim::production::{
    ProductionCategory, build_options_for_owner, placement_preview_for_owner_with_overlays,
    power_balance_for_owner,
};
use crate::sim::runtime::SimRuntime;
use crate::sim::world::{EntryBaseAction, EntryClickAction, FrameEffects, Simulation, TickLane};
use crate::skirmish_launch::{AiDifficulty, LaunchCountry};
use crate::util::fixed_math::SIM_TICK_HZ;

use super::command::{Order, Request};
use super::live::ObjectIds;
use super::observe::{
    BuildOption, Event, Factory, FinishReason, House, Object, Observation, SCHEMA,
};

const MAX_STEP: u32 = 4096;
pub(super) const FACTORY_CATEGORIES: [ProductionCategory; 6] = [
    ProductionCategory::Building,
    ProductionCategory::Defense,
    ProductionCategory::Infantry,
    ProductionCategory::Vehicle,
    ProductionCategory::Aircraft,
    ProductionCategory::Ship,
];

pub struct SessionOptions {
    pub retail_dir: PathBuf,
    pub map: String,
    pub seed: u32,
    pub opponents: Vec<(LaunchCountry, AiDifficulty)>,
    pub max_ticks: Option<u64>,
    /// The local player watches the computer houses play each other, as the
    /// Skirmish page's Observer does: it needs two opponents or more.
    pub spectate: bool,
    /// Bot seats (RFC 0001 6j): (opponent index in `opponents`, a bot file
    /// in the Bots folder, `bot_files::bots_dir`).
    pub bots: Vec<(usize, String)>,
}

pub struct Session {
    runtime: SimRuntime,
    house: InternedId,
    max_ticks: Option<u64>,
    spectate: bool,
}

impl Session {
    pub fn start(options: SessionOptions) -> Result<(Self, Event), String> {
        let mut launch = headless_scenario::battle_session(&options.map, &options.opponents);
        if options.spectate {
            if options.opponents.len() < 2 {
                return Err("--spectate needs two opponents or more".into());
            }
            let local = &mut launch.humans[0];
            local.set_observer(true);
            local.slot.color_index = crate::rules::skirmish_colors::OBSERVER_PRIORITY;
        }
        let bots = options
            .bots
            .iter()
            .map(|(opponent, file)| {
                let seat = launch
                    .opponents
                    .get(*opponent)
                    .ok_or_else(|| format!("--bot {}: no such opponent", opponent + 1))?;
                Ok(crate::skirmish_launch::BotSeat {
                    raw_slot_index: seat.raw_slot_index,
                    file: file.clone(),
                    sha256: crate::bot_files::digest_of(file)?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        launch.set_bot_seats(bots)?;
        let loaded = headless_scenario::load_session(
            &options.retail_dir,
            &options.map,
            options.seed,
            launch,
        )?;
        let sim = loaded.sim();
        let house = sim
            .session()
            .current_house()
            .filter(|id| sim.houses().contains_key(id))
            .ok_or("skirmish did not load a local house")?;
        let mut session = Self::from_runtime(loaded.runtime, house, options.max_ticks);
        session.spectate = options.spectate;
        let ready = Event::Ready {
            schema: SCHEMA,
            map: options.map,
            seed: options.seed,
            observation: session.view().observe(),
        };
        Ok((session, ready))
    }

    /// A session over a runtime the caller built, for a match loaded some
    /// other way and for tests that need no retail files.
    pub fn from_runtime(runtime: SimRuntime, house: InternedId, max_ticks: Option<u64>) -> Self {
        Self {
            runtime,
            house,
            max_ticks,
            spectate: false,
        }
    }

    fn sim(&self) -> &Simulation {
        &self.runtime.simulation
    }

    fn view(&self) -> PlayerView<'_> {
        PlayerView {
            runtime: &self.runtime,
            house: self.house,
            ids: None,
            full_map: false,
        }
    }

    pub fn eof(&self) -> Event {
        self.finish(FinishReason::Eof)
    }

    pub fn handle(&mut self, request: Request) -> Event {
        let result = match request {
            Request::Quit => return self.finish(FinishReason::Quit),
            Request::Tick { ticks } if (1..=MAX_STEP).contains(&ticks) => return self.step(ticks),
            Request::Tick { .. } => Err(format!("ticks must be in 1..={MAX_STEP}")),
            Request::Order { order } => self.queue(order),
            query => self.view().query(query),
        };
        result.unwrap_or_else(|message| Event::Error {
            message,
            fatal: false,
        })
    }

    fn queue(&mut self, order: Order) -> Result<Event, String> {
        let payload = self.view().prepare_order(order)?;
        let sim = self.sim();
        let tick = sim.session().tick();
        let envelope = match payload {
            Command::DeployMcv { entity_id } => {
                // D-key Event9 (0x00730AF0 → 0x004C76BC): the record is the
                // DEPLOY event itself. The receiver's weapons-factory cell
                // gate (0x004C778A..0x004C77DE) runs where native runs it.
                // The sender above checks the actor's ownership before
                // constructing the record.
                let record = sim
                    .encode_deploy_record(self.house, entity_id)
                    .ok_or("could not encode deploy event")?;
                CommandEnvelope::synchronized(record, tick)
            }
            payload => CommandEnvelope::new(self.house, tick, payload),
        };
        if !self.runtime.simulation.issue_local_command(envelope) {
            return Err("local command queue refused the order".into());
        }
        Ok(Event::Queued { tick })
    }

    fn step(&mut self, ticks: u32) -> Event {
        let tick = self.sim().session().tick();
        let remaining = self
            .max_ticks
            .map_or(u64::MAX, |limit| limit.saturating_sub(tick));
        let mut effects = FrameEffects::default();
        for _ in 0..u64::from(ticks).min(remaining) {
            let frame = match self.runtime.advance_frame(
                &[],
                1000 / SIM_TICK_HZ,
                TickLane::Ordinary,
                &mut effects,
            ) {
                Ok(frame) => frame,
                Err(error) => {
                    return Event::Error {
                        message: error.to_string(),
                        fatal: true,
                    };
                }
            };
            if frame.network_waiting || frame.network_failure.is_some() || frame.outcome_waiting {
                return Event::Error {
                    message: "headless skirmish suspended its frame".into(),
                    fatal: true,
                };
            }
            if !frame.tick.frame_committed {
                // A spectator's view holds the end of a match it took no
                // side in, not a defeat of its own.
                let outcome = (!self.spectate)
                    .then(|| self.sim().ready_outcome_for_owner(self.house))
                    .flatten();
                let reason = match outcome {
                    Some(outcome) => match outcome.kind {
                        HouseOutcomeKind::Victory => FinishReason::Victory,
                        HouseOutcomeKind::Defeat => FinishReason::Defeat,
                    },
                    None => FinishReason::MatchEnded,
                };
                return self.finish(reason);
            }
        }
        if self
            .max_ticks
            .is_some_and(|limit| self.sim().session().tick() >= limit)
        {
            return self.finish(FinishReason::TickLimit);
        }
        Event::State {
            observation: self.view().observe(),
        }
    }

    fn finish(&self, reason: FinishReason) -> Event {
        Event::Finished {
            reason,
            observation: self.view().observe(),
        }
    }
}

/// Borrow the current world for one request. Offline skirmishes use diagnostic
/// ids and cell visibility. A live player supplies a private set of object ids.
pub(super) struct PlayerView<'a> {
    pub(super) runtime: &'a SimRuntime,
    pub(super) house: InternedId,
    pub(super) ids: Option<&'a mut ObjectIds>,
    pub(super) full_map: bool,
}

impl PlayerView<'_> {
    fn sim(&self) -> &Simulation {
        &self.runtime.simulation
    }

    pub(super) fn query(self, request: Request) -> Result<Event, String> {
        match request {
            Request::State => Ok(Event::State {
                observation: self.observe(),
            }),
            Request::BuildOptions => Ok(self.build_options()),
            Request::Placement { type_name, x, y } => self.placement(&type_name, x, y),
            Request::Cell { x, y } => self.cell(x, y),
            _ => Err("request is unavailable in this session".into()),
        }
    }

    fn stable_id(&self, id: u64) -> Result<u64, String> {
        match &self.ids {
            Some(ids) => ids
                .resolve(id)
                .ok_or_else(|| format!("unknown player object {id}")),
            None => Ok(id),
        }
    }

    /// Resolve only observed ids and check the actors and targets again at
    /// issue time. A move, capture or change of sight may have happened while
    /// the agent was deciding.
    pub(super) fn prepare_order(&self, mut order: Order) -> Result<Command, String> {
        let sim = self.sim();
        if sim.session().input_locked() {
            return Err("scenario input is locked".into());
        }
        if let Some(reason) = order.rejects() {
            return Err(reason.into());
        }
        for id in order.actors_mut() {
            let stable = self.stable_id(*id)?;
            if !sim.entities().get(stable).is_some_and(|actor| {
                actor.owner() == self.house
                    && actor.is_alive()
                    && actor.is_active()
                    && !actor.in_limbo()
            }) {
                return Err(format!("object {id} is not an active local actor"));
            }
            *id = stable;
        }
        for id in order.referenced_mut() {
            let stable = self.stable_id(*id)?;
            if !sim.entities().get(stable).is_some_and(|target| {
                target.is_alive()
                    && !target.in_limbo()
                    && (target.owner() == self.house || self.contact_visible(target))
            }) {
                return Err(format!("object {id} is not a visible living object"));
            }
            *id = stable;
        }
        if let Some((x, y)) = order.cell() {
            self.terrain_cell(x, y)?;
        }
        if self.ids.is_some()
            && let Order::Place { type_name, x, y } = &order
        {
            self.check_placement(type_name, *x, *y)?;
        }
        let rules = &self.runtime.resources.rules;
        // Resolve aliases and check sight first. Never probe a hidden target's
        // type, availability or alliance via an entry error.
        match &order {
            Order::EnterBuilding { unit, target } => {
                let garrison = sim
                    .entities()
                    .get(*target)
                    .filter(|e| e.category() == EntityCategory::Structure)
                    .and_then(|e| sim.interner().object_type(e.type_ref(), rules))
                    .is_some_and(|kind| kind.can_be_occupied);
                if !garrison || !sim.can_enter_transport(rules, *unit, *target) {
                    return Err("Cannot garrison this building. Check the infantry, owner, health and free slots.".into());
                }
            }
            Order::EnterVehicle { unit, target } => {
                let vehicle = sim.entities().get(*target).is_some_and(|e| {
                    matches!(
                        e.category(),
                        EntityCategory::Unit | EntityCategory::Aircraft
                    )
                });
                // The live sender asks the ordinary click owner with its full
                // input context. Offline play has only the passenger rows.
                if !vehicle
                    || (self.ids.is_none()
                        && sim.entry_click_action_with(
                            &sim.control_projection(),
                            *unit,
                            *target,
                            EntryBaseAction::Other,
                            rules,
                        ) != Some(EntryClickAction::Enter))
                {
                    return Err(
                        "Choose a stationary friendly transport with room for this unit.".into(),
                    );
                }
            }
            _ => {}
        }
        let payload = order.into_command(|name, super_weapon| {
            let known = if super_weapon {
                rules.super_weapon(name).is_some()
            } else {
                rules.object(name).is_some()
            };
            known
                .then(|| sim.interner().get(name))
                .flatten()
                .ok_or_else(|| format!("unknown order type {name:?}"))
        })?;
        // The simulation's issue boundary owns control-grant admission
        // (`Simulation::can_issue_local_command`, as the app's sender uses
        // it). The receiver rechecks the subjects against the live state;
        // the checks above only explain a refusal to the driver.
        if !sim.can_issue_local_command(&payload, rules) {
            return Err("the simulation refuses this order".into());
        }
        Ok(payload)
    }

    pub(super) fn contact_visible(&self, target: &crate::sim::game_entity::GameEntity) -> bool {
        let sim = self.sim();
        if self.ids.is_none() {
            return sim.fog().is_cell_visible(
                self.house,
                target.position.rx(),
                target.position.ry(),
            );
        }
        // The screen's sight gate covers shroud, gaps, cloaks and sensors.
        // Undetected disguises stay hidden to protect their real identity.
        let seen = if self.full_map {
            crate::sim::world::object_visible_on_known_cell(
                sim.interner(),
                sim.session(),
                sim.fog(),
                sim.house_alliances(),
                target,
                &self.runtime.resources.rules,
                self.house,
            )
        } else {
            !sim.fog().is_object_fogged(self.house, target.stable_id())
                && crate::sim::world::object_seen_by(
                    sim.interner(),
                    sim.session(),
                    sim.fog(),
                    sim.house_alliances(),
                    sim.resolved_terrain(),
                    &self.runtime.resources.rules,
                    target,
                    self.house,
                )
        };
        seen && !target.is_disguised_to(
            self.house,
            Some(sim.fog()),
            Some(sim.house_alliances()),
            sim.interner(),
        )
    }

    fn check_placement(&self, name: &str, x: u16, y: u16) -> Result<(), String> {
        let obj = self
            .runtime
            .resources
            .rules
            .object(name)
            .filter(|obj| obj.category == ObjectCategory::Building)
            .ok_or_else(|| format!("unknown building type {name:?}"))?;
        if self.ids.is_none() {
            return Ok(());
        }
        let sim = self.sim();
        let current = sim.effective_fog_of_war(Some(self.house));
        // Checking only the anchor would let a preview probe through the
        // edge of the shroud. Include sparse and offset foundations too.
        let shown = |dx, dy| {
            x.checked_add_signed(dx)
                .zip(y.checked_add_signed(dy))
                .is_some_and(|(cx, cy)| {
                    self.terrain_cell(cx, cy).is_ok()
                        && sim.fog().shows_objects_to(
                            self.house,
                            cx,
                            cy,
                            current,
                            sim.resolved_terrain(),
                        )
                })
        };
        if !shown(0, 0) || !obj.foundation.cell_offsets().all(|(dx, dy)| shown(dx, dy)) {
            return Err("placement needs a visible foundation".into());
        }
        Ok(())
    }

    fn build_options(&self) -> Event {
        let sim = self.sim();
        let names = sim.interner();
        let options = build_options_for_owner(
            sim,
            &self.runtime.resources.rules,
            names.resolve(self.house),
        )
        .into_iter()
        .filter(|option| option.enabled)
        .map(|option| BuildOption {
            type_name: names.resolve(option.type_id).to_owned(),
            category: option.queue_category,
            cost: option.cost,
        })
        .collect();
        Event::BuildOptions { options }
    }

    pub(super) fn placement(&self, name: &str, x: u16, y: u16) -> Result<Event, String> {
        self.terrain_cell(x, y)?;
        self.check_placement(name, x, y)?;
        let rules = &self.runtime.resources.rules;
        let sim = self.sim();
        let preview = placement_preview_for_owner_with_overlays(
            sim,
            rules,
            sim.interner().resolve(self.house),
            name,
            x,
            y,
            Some(rules.overlay_registry()),
        )
        .ok_or("placement preview unavailable")?;
        Ok(Event::Placement {
            valid: preview.valid,
            in_build_area: preview.in_build_area,
            foundation_visible: preview.foundation_visible,
            reason: if self.ids.is_some() {
                // The cursor can mark a blocked cell without identifying a hidden blocker.
                None
            } else {
                preview.reason.map(|reason| reason.label())
            },
        })
    }

    fn terrain_cell(
        &self,
        x: u16,
        y: u16,
    ) -> Result<&crate::map::resolved_terrain::ResolvedTerrainCell, String> {
        self.sim()
            .resolved_terrain()
            .and_then(|terrain| terrain.cell(x, y))
            .ok_or_else(|| format!("cell ({x}, {y}) is outside the map"))
    }

    pub(super) fn sight(&self, x: u16, y: u16) -> (bool, bool) {
        if self.full_map {
            return (true, true);
        }
        let fog = self.sim().fog();
        if self.ids.is_some() {
            let terrain = self.sim().resolved_terrain();
            (
                fog.shows_objects_to(self.house, x, y, true, terrain),
                fog.shows_objects_to(self.house, x, y, false, terrain),
            )
        } else {
            (
                fog.is_cell_visible(self.house, x, y),
                fog.is_cell_revealed(self.house, x, y),
            )
        }
    }

    fn cell(&self, x: u16, y: u16) -> Result<Event, String> {
        let cell = self.terrain_cell(x, y)?;
        let (visible, revealed) = self.sight(x, y);
        Ok(Event::Cell {
            x,
            y,
            revealed,
            visible,
            level: revealed.then_some(cell.level),
            land_type: revealed.then_some(cell.land_type),
        })
    }

    pub(super) fn observable(&self, entity: &crate::sim::game_entity::GameEntity) -> bool {
        entity.is_alive()
            && !entity.in_limbo()
            && (entity.owner() == self.house || self.contact_visible(entity))
    }

    pub(super) fn object(&self, entity: &crate::sim::game_entity::GameEntity) -> Object {
        let names = self.runtime.simulation.interner();
        let kind = self
            .ids
            .as_ref()
            .and_then(|_| names.object_type(entity.type_ref(), &self.runtime.resources.rules));
        let garrison_capacity = kind
            .filter(|k| entity.category() == EntityCategory::Structure && k.can_be_occupied)
            .map(|k| k.max_number_occupants);
        let passenger_capacity = kind
            .filter(|k| {
                matches!(
                    entity.category(),
                    EntityCategory::Unit | EntityCategory::Aircraft
                ) && k.passengers > 0
            })
            .map(|k| k.passengers);
        let own = entity.owner() == self.house;
        let role = entity.passenger_role();
        Object {
            id: entity.stable_id(),
            type_name: names.resolve(entity.type_ref()).to_owned(),
            owner: names.resolve(entity.owner()).to_owned(),
            category: entity.category(),
            x: entity.position.rx(),
            y: entity.position.ry(),
            health: entity.health.current(),
            garrison_capacity,
            occupants: (own && garrison_capacity.is_some()).then(|| role.occupants().count()),
            passenger_capacity,
            passenger_count: (own && passenger_capacity.is_some()).then(|| role.passenger_count()),
            passenger_load: (own && passenger_capacity.is_some())
                .then(|| role.cargo().map_or(0, |cargo| cargo.total_size())),
        }
    }

    pub(super) fn observe(self) -> Observation {
        let sim = &self.runtime.simulation;
        let names = sim.interner();
        let economy = sim.houses().get(&self.house).map(|house| house.economy());
        let (power_output, power_drain) = power_balance_for_owner(
            sim,
            &self.runtime.resources.rules,
            names.resolve(self.house),
        );
        let house = House {
            name: names.resolve(self.house).to_owned(),
            credits: economy.map_or(0, |economy| economy.credits()),
            spent_credits: economy.map_or(0, |economy| economy.spent_credits()),
            power_output,
            power_drain,
        };
        let mut units = Vec::new();
        let mut contacts = Vec::new();
        for entity in sim.entities().values_sorted() {
            if !self.observable(entity) {
                continue;
            }
            let rows = if entity.owner() == self.house {
                &mut units
            } else {
                &mut contacts
            };
            rows.push(self.object(entity));
        }
        let registry = sim.production().factories();
        let factories = FACTORY_CATEGORIES
            .into_iter()
            .filter_map(|category| {
                let view = registry.view(self.house, category)?;
                let object = view.object?;
                Some(Factory {
                    category,
                    type_name: names.resolve(object.type_id).to_owned(),
                    progress: view.progress,
                    state: view.cameo_state(),
                    queue: view
                        .queue
                        .iter()
                        .map(|entry| names.resolve(entry.type_id).to_owned())
                        .collect(),
                })
            })
            .collect();
        let (map_width, map_height) = sim
            .resolved_terrain()
            .map_or((0, 0), |terrain| (terrain.width(), terrain.height()));
        let tick = sim.session().tick();
        let binary_frame = sim.session().binary_frame();
        let state_hash = if let Some(ids) = self.ids {
            ids.publish(units.iter_mut().chain(&mut contacts));
            String::new()
        } else {
            format!("{:016x}", sim.state_hash())
        };
        Observation {
            tick,
            binary_frame,
            state_hash,
            map_width,
            map_height,
            house,
            units,
            contacts,
            factories,
        }
    }
}
