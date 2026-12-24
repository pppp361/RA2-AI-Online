//! One agent's requests against a running match. The network client owns the
//! simulation clock and the only path from player input to the packet queue.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::command::{Order, Request};
use super::observe::{Object, Observation};
use super::protocol::MAX_LINE_BYTES;
use super::session::PlayerView;
use crate::sim::command::Command;
use crate::sim::intern::InternedId;
use crate::sim::runtime::SimRuntime;

#[path = "tactical.rs"]
mod tactical;
pub use tactical::{ground_symbol, resource_symbol};
#[path = "watch.rs"]
mod watch;

/// Only the last observation's actionable ids. An object keeps its alias while
/// visible. Once missing from an observation, its old alias cannot be reused,
/// even when the same object reappears. No hidden object consumes an alias.
#[derive(Default)]
pub(super) struct ObjectIds {
    next: u64,
    by_object: BTreeMap<u64, u64>,
    by_alias: BTreeMap<u64, u64>,
}

impl ObjectIds {
    fn alias(&mut self, stable: u64) -> u64 {
        *self.by_object.entry(stable).or_insert_with(|| {
            self.next += 1;
            self.by_alias.insert(self.next, stable);
            self.next
        })
    }

    pub(super) fn publish<'a>(&mut self, objects: impl Iterator<Item = &'a mut Object>) {
        let previous = std::mem::take(&mut self.by_object);
        self.by_alias.clear();
        for row in objects {
            let stable = row.id;
            let alias = previous.get(&stable).copied().unwrap_or_else(|| {
                self.next += 1;
                self.next
            });
            self.by_object.insert(stable, alias);
            self.by_alias.insert(alias, stable);
            row.id = alias;
        }
    }

    pub(super) fn resolve(&self, id: u64) -> Option<u64> {
        self.by_alias.get(&id).copied()
    }
}

/// The local, non-spectating participant. Create one per match.
pub struct LivePlayer {
    house: InternedId,
    ids: ObjectIds,
    max_orders: usize,
    cooldown: u64,
    next_order_tick: u64,
    full_map: bool,
    watch: watch::Watch,
}

impl LivePlayer {
    pub fn new(house: InternedId) -> Self {
        Self::with_limits(house, 32, 0)
    }

    /// Local input policy selected on the host's skirmish page. The simulation
    /// continues while the controller waits for its next order opportunity.
    pub fn with_limits(house: InternedId, max_orders: usize, cooldown_ticks: u32) -> Self {
        Self {
            house,
            ids: ObjectIds::default(),
            max_orders: max_orders.clamp(1, 32),
            cooldown: u64::from(cooldown_ticks.min(150)),
            next_order_tick: 0,
            full_map: false,
            watch: watch::Watch::default(),
        }
    }

    /// Host permission for this observer only. Never write the synchronized fog planes.
    pub fn with_full_map(mut self, full_map: bool) -> Self {
        self.full_map = full_map;
        self
    }

    /// Give delegated actors a disjoint range. A model ID used with
    /// base=human (or the reverse) must never select an unrelated actor.
    pub fn assisted(house: InternedId, max_orders: usize, cooldown_ticks: u32) -> Self {
        let mut player = Self::with_limits(house, max_orders, cooldown_ticks);
        player.ids.next = 1 << 40;
        player
    }

    pub fn owner(&self) -> InternedId {
        self.house
    }

    /// Resolve a batch only in this player's primary view and charge the
    /// same local order budget. The client encodes the network event.
    pub fn transfer(
        &mut self,
        rt: &mut SimRuntime,
        objects: &[u64],
        mut issue: impl FnMut(&mut SimRuntime, u64) -> Result<(), String>,
    ) -> Result<Value, String> {
        let sim = &rt.simulation;
        if sim.session().current_house() != Some(self.house) {
            return Err("Transfers require your own base.".into());
        }
        let tick = sim.session().tick();
        self.check_budget(tick, objects.len())?;
        let mut results = Vec::new();
        for (i, &id) in objects.iter().enumerate() {
            let result = self
                .ids
                .resolve(id)
                .filter(|&stable| {
                    !objects[..i].contains(&id)
                        && rt
                            .simulation
                            .entities()
                            .get(stable)
                            .is_some_and(|e| e.owner() == self.house)
                })
                .ok_or_else(|| "Use a distinct object from your own current state.".to_owned())
                .and_then(|stable| issue(rt, stable));
            results.push(match result {
                Ok(()) => {
                    self.next_order_tick = tick.saturating_add(self.cooldown);
                    json!({"id":id,"queued":true})
                }
                Err(error) => json!({"id":id,"queued":false,"error":error}),
            });
        }
        Ok(
            json!({"event":"transfer_assets","tick":tick,"results":results,
                  "next_order_tick":self.next_order_tick.max(tick)}),
        )
    }

    /// One ground click on a visible, owned yard counts as one model action.
    pub fn repack_mcv(
        &mut self,
        rt: &mut SimRuntime,
        building: u64,
        cell: (u16, u16),
        issue: impl FnOnce(&mut SimRuntime, InternedId, u64, (u16, u16)) -> Result<(), String>,
    ) -> Result<Value, String> {
        let tick = rt.simulation.session().tick();
        self.check_budget(tick, 1)?;
        let id = self
            .ids
            .resolve(building)
            .ok_or("Use the construction yard ID from a fresh state.")?;
        issue(rt, self.house, id, cell)?;
        self.next_order_tick = tick.saturating_add(self.cooldown);
        Ok(
            json!({"event":"repack_mcv","queued":true,"tick":tick,"target":cell,
            "next_order_tick":self.next_order_tick}),
        )
    }

    fn check_budget(&self, tick: u64, count: usize) -> Result<(), String> {
        if tick < self.next_order_tick {
            return Err(format!(
                "no orders sent at tick {tick}, next order tick is {}",
                self.next_order_tick
            ));
        }
        if !(1..=self.max_orders).contains(&count) {
            return Err(format!("send between 1 and {} orders", self.max_orders));
        }
        Ok(())
    }

    fn view<'a>(&'a mut self, runtime: &'a SimRuntime) -> PlayerView<'a> {
        PlayerView {
            runtime,
            house: self.house,
            ids: Some(&mut self.ids),
            full_map: self.full_map,
        }
    }

    /// The same player view for the initial and later observations.
    pub fn observe(&mut self, rt: &SimRuntime) -> Observation {
        self.view(rt).observe()
    }

    /// Accept one request at an input boundary. The caller encodes each
    /// admitted order through the live client's sender. A successful enqueue
    /// is not an execution receipt; a subsequent state shows the outcome.
    pub fn handle(
        &mut self,
        rt: &mut SimRuntime,
        line: &str,
        mut issue: impl FnMut(&mut SimRuntime, Command) -> Result<(), String>,
    ) -> Result<Value, String> {
        if line.len() > MAX_LINE_BYTES {
            return Err(format!("request exceeds {MAX_LINE_BYTES} bytes"));
        }
        if !rt
            .simulation
            .session()
            .current_house()
            .is_some_and(|issuer| {
                issuer == self.house || rt.simulation.can_harness_assist(issuer, self.house)
            })
        {
            return Err("local player is unavailable".into());
        }
        let request: Request = match serde_json::from_str(line) {
            Ok(request) => request,
            Err(original) => {
                let query = serde_json::from_str(line).map_err(|_| original.to_string())?;
                return self.map_query(rt, query);
            }
        };
        let tick = rt.simulation.session().tick();
        match request {
            Request::Orders { orders } => {
                self.check_budget(tick, orders.len())?;
                let mut results = Vec::with_capacity(orders.len());
                for raw in orders {
                    let result = serde_json::from_value::<Order>(raw)
                        .map_err(|e| e.to_string())
                        .and_then(|order| self.view(rt).prepare_order(order))
                        .and_then(|payload| issue(rt, payload));
                    results.push(match result {
                        Ok(()) => {
                            self.next_order_tick = tick.saturating_add(self.cooldown);
                            json!({"queued": true})
                        }
                        Err(error) => json!({"queued": false, "error": error}),
                    });
                }
                Ok(
                    json!({"event": "orders", "tick": tick, "next_order_tick": self.next_order_tick.max(tick), "results": results}),
                )
            }
            Request::Order { order } => {
                self.check_budget(tick, 1)?;
                let payload = self.view(rt).prepare_order(order)?;
                issue(rt, payload)?;
                self.next_order_tick = tick.saturating_add(self.cooldown);
                Ok(json!({"event": "queued", "tick": tick}))
            }
            query => {
                let event = self.view(rt).query(query)?;
                let mut data = serde_json::to_value(&event).map_err(|error| error.to_string())?;
                if let super::Event::State { observation } = &event {
                    // The opening roster alone cannot track a change of alliance.
                    // Send one live relation per visible contact owner to the MCP bridge.
                    let mut relations = BTreeMap::new();
                    for contact in &observation.contacts {
                        let owner = contact.owner.as_str();
                        if !relations.contains_key(owner)
                            && let Some(id) = rt.simulation.interner().get(owner)
                        {
                            relations.insert(owner, tactical::side_for(rt, self.house, id));
                        }
                    }
                    data["relations"] = json!(relations);
                }
                Ok(data)
            }
        }
    }
}
