//! Lightweight changes between committed observations. Avoid JSON snapshots in
//! the frame loop, and never treat an enemy entering the fog as a kill.
use super::{InternedId, LivePlayer, PlayerView, SimRuntime};
use crate::map::entities::EntityCategory;
use crate::play_cli::session::FACTORY_CATEGORIES;
use crate::sim::production::BuildQueueState;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
struct Seen {
    tick: u64,
    own: bool,
    alias: Option<u64>,
    building: bool,
    hp: i32,
    finished: bool,
    kind: InternedId,
    pos: [u16; 2],
}

#[derive(Default)]
pub(super) struct Watch {
    next_tick: u64,
    objects: BTreeMap<u64, Seen>,
    losses: [u32; 2],
    ready: [Option<InternedId>; FACTORY_CATEGORIES.len()],
}

impl LivePlayer {
    /// Capture battle changes even while a controller is deciding what to do.
    /// An empty sample does not wake the controller or write to the pipe.
    pub fn battle_events(&mut self, rt: &SimRuntime) -> Option<Value> {
        let sim = &rt.simulation;
        let tick = sim.session().tick();
        let w = &mut self.watch;
        if tick < w.next_tick {
            return None;
        }
        let initial = w.next_tick == 0;
        w.next_tick = tick.saturating_add(5);
        let names = sim.interner();
        let mut events = Vec::new();
        let mut dropped = 0usize;
        let mut push = |build: &mut dyn FnMut() -> Value| {
            if events.len() < 64 {
                events.push(build());
            } else {
                dropped += 1;
            }
        };
        let mut sides = BTreeMap::new();
        for e in sim.entities().values_sorted() {
            if !e.is_alive() || e.in_limbo() {
                continue;
            }
            let own = e.owner() == self.house;
            if !own {
                let side = *sides
                    .entry(e.owner())
                    .or_insert_with(|| super::tactical::side_for(rt, self.house, e.owner()));
                if side != "enemy" {
                    continue;
                }
                let view = PlayerView {
                    runtime: rt,
                    house: self.house,
                    ids: Some(&mut self.ids),
                    full_map: self.full_map,
                };
                if !view.contact_visible(e) {
                    continue;
                }
            }
            let id = e.stable_id();
            let hp = e.health.current();
            let building = e.category() == EntityCategory::Structure;
            let finished = own && building && !e.building_up();
            let kind = e.type_ref();
            let pos = [e.position.rx(), e.position.ry()];
            let previous = w.objects.insert(
                id,
                Seen {
                    tick,
                    own,
                    alias: own.then(|| self.ids.alias(id)),
                    building,
                    hp,
                    finished,
                    kind,
                    pos,
                },
            );
            if initial {
                continue;
            }
            let old = previous.as_ref().filter(|o| o.own == own && o.kind == kind);
            let change = if !own && old.is_none() {
                Some("enemy_spotted")
            } else if finished && !old.is_some_and(|o| o.finished) {
                Some("building_completed")
            } else if own && old.is_some_and(|o| o.hp > hp) {
                Some("under_attack")
            } else {
                None
            };
            if let Some(event) = change {
                push(&mut || {
                    json!({"kind":event,"tick":tick,"type_name":names.resolve(kind),
                    "id":self.ids.alias(id),"x":pos[0],"y":pos[1],"health":hp,
                    "previous_health":old.map(|o|o.hp)})
                });
            }
        }
        // Unit -> building conversion removes the original entity without a
        // loss. Use the same admitted loss counters as the score screen. Keep
        // the last player alias even when an intervening state retired it.
        let mut missing = [Vec::new(), Vec::new()];
        w.objects.retain(|id, o| {
            if o.tick == tick {
                return true;
            }
            if o.own && sim.entities().get(*id).is_none_or(|e| !e.is_alive()) {
                missing[usize::from(o.building)].push(*o);
            }
            if let Some(alias) = self.ids.by_object.remove(id) {
                self.ids.by_alias.remove(&alias);
            }
            false
        });
        if let Some(house) = sim.houses().get(&self.house) {
            let stats = house.stats();
            let totals = [stats.units_lost(), stats.buildings_lost()];
            for (i, candidates) in missing.iter().enumerate() {
                let count = totals[i].saturating_sub(w.losses[i]);
                if initial || count == 0 {
                    continue;
                }
                let category = if i == 0 { "unit" } else { "building" };
                if candidates.len() != count as usize {
                    // Ambiguous attribution, e.g. deployment and combat in
                    // the same sample. Do not name the wrong target.
                    push(&mut || {
                        json!({"kind":"unit_destroyed","tick":tick,
                        "category":category,"count":count})
                    });
                    continue;
                }
                for o in candidates {
                    push(&mut || {
                        json!({"kind":"unit_destroyed","tick":tick,
                        "category":category,"count":1,"type_name":names.resolve(o.kind),
                        "id":o.alias,"x":o.pos[0],"y":o.pos[1]})
                    });
                }
            }
            w.losses = totals;
        }
        for (slot, category) in FACTORY_CATEGORIES.into_iter().enumerate() {
            let ready = sim
                .production()
                .factories()
                .view(self.house, category)
                .and_then(|v| {
                    (v.cameo_state() == BuildQueueState::Done).then_some(v.object?.type_id)
                });
            if let Some(ty) = ready
                && w.ready[slot] != ready
                && !initial
            {
                push(
                    &mut || json!({"kind":"production_ready","tick":tick,"category":category,"type_name":names.resolve(ty)}),
                );
            }
            w.ready[slot] = ready;
        }
        (!events.is_empty())
            .then(|| json!({"event":"battle_events","tick":tick,"events":events,"dropped":dropped}))
    }
}
