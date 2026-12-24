//! Opt-in local Harness team commands. A grant never changes a House's owner,
//! funds, or factory slots. A gift is an ordinary synchronized object transfer.

use super::{
    CommandCapability, CommandRecord, CommandRefusal, EntityCategory, FrameEffects, HouseAlliances,
    Houses, InternedId, RuleSet, ScenarioSession, Simulation, StringInterner, command_sender_owner,
    records,
};
use crate::sim::command::{
    HarnessTransferRecord, VERA_HARNESS_BATCH_TRANSFER_OPCODE, VERA_HARNESS_TRANSFER_OPCODE,
};
use crate::sim::production::ProductionCategory;
use crate::sim::world::SimSoundEvent;

pub(super) fn live_teammates(
    interner: &StringInterner,
    session: &ScenarioSession,
    houses: &Houses,
    alliances: &HouseAlliances,
    owner: InternedId,
    recipient: InternedId,
) -> bool {
    let active = |id| {
        houses.get(&id).is_some_and(|house| {
            !house.is_defeated()
                && !house.is_to_die()
                && !house.left_game()
                && (!house.is_human()
                    || session.network_command_timing().is_none_or(|timing| {
                        houses
                            .index_of(id)
                            .and_then(|index| i8::try_from(index).ok())
                            .is_some_and(|source| timing.admits_source(source))
                    }))
        })
    };
    owner != recipient
        && active(owner)
        && active(recipient)
        && alliances.is_allied(interner, owner, recipient)
        && alliances.is_allied(interner, recipient, owner)
}

impl Simulation {
    // Harness matches admit separate Houses only, so a model's primary
    // House index is also its authenticated network source.
    fn harness_source(&self, owner: InternedId, target: InternedId) -> Option<i8> {
        if self.session.shares_houses()
            || !self.houses.get(&owner)?.is_human()
            || !live_teammates(
                &self.interner,
                &self.session,
                &self.houses,
                &self.house_alliances,
                owner,
                target,
            )
        {
            return None;
        }
        i8::try_from(self.houses.index_of(owner)?).ok()
    }

    pub fn can_harness_assist(&self, owner: InternedId, target: InternedId) -> bool {
        self.session.harness_assist_enabled()
            && self.harness_source(owner, target).is_some_and(|source| {
                self.control_scope_for_source(source, target)
                    .permits(CommandCapability::FullControl)
            })
    }

    pub fn can_harness_transfer_to(&self, owner: InternedId, recipient: InternedId) -> bool {
        self.session.harness_transfer_enabled()
            && self
                .harness_source(owner, recipient)
                .zip(
                    self.houses
                        .index_of(recipient)
                        .and_then(|i| u8::try_from(i).ok()),
                )
                .is_some_and(|(source, target)| {
                    self.session.permits_harness_transfer(source, target)
                })
    }

    fn validate_harness_transfer(
        &self,
        owner: InternedId,
        entity_id: u64,
        recipient: InternedId,
        rules: &RuleSet,
    ) -> Result<(), &'static str> {
        if !self.can_harness_transfer_to(owner, recipient) {
            return Err("Transfer requires an active teammate and host permission");
        }
        let entity = self
            .substrate
            .entities
            .get(entity_id)
            .ok_or("Object is gone")?;
        if entity.owner() != owner {
            return Err("Only your own objects can be transferred");
        }
        if !entity.is_alive()
            || !entity.lifecycle.object_alive()
            || entity.lifecycle.in_limbo()
            || entity.death.is_dying()
        {
            return Err("Object is not active on the map");
        }
        // UnitClass::ChangeOwner 0x007463A0 recurses through followers,
        // BuildingClass::ChangeOwner 0x00448559 can take docked units along.
        // Keep this operation scoped to the one object the model named.
        let passengers = entity.passenger_role();
        if entity.unit_follower().is_some()
            || entity.is_unit_follower()
            || entity
                .spawn_manager()
                .is_some_and(|manager| manager.count_launching_spawns() != 0)
            || entity.seldom.slave.owner().is_some()
            || entity.seldom.spawn_owner_id.owner().is_some()
            || entity.seldom.mind_control.controller().is_some()
            || entity.seldom.mind_control.house_controller().is_some()
            || entity
                .capture_manager()
                .is_some_and(|manager| manager.count() > 0)
            || passengers.carrier_link().is_some()
            || passengers.passenger_count() != 0
            || !passengers.occupants().is_empty()
            || entity.bunker.occupant().is_some()
            || entity.bunker.link() != crate::sim::docking::bunker_link::BunkerLink::None
            || entity.seldom.radio_contacts.iter_live().next().is_some()
        {
            return Err("Object is linked, occupied, docked, or under control");
        }
        // BuildingClass::ChangeOwner 0x004486DF drops the prior building
        // factory. Never sacrifice a pending, suspended or completed order.
        if entity.category() == EntityCategory::Structure {
            let factories = self.production.factories();
            let busy = |category| {
                factories
                    .owner_view(owner, category)
                    .is_some_and(|f| f.object.is_some() || !f.queue.is_empty())
            };
            if factories
                .building_factory(entity_id)
                .is_some_and(|f| f.object().is_some() || !f.queue().is_empty())
                || self
                    .object_type(entity.type_ref(), rules)
                    .and_then(crate::sim::production::factory_category_for_building)
                    .is_some_and(|category| {
                        busy(category)
                            || category == ProductionCategory::Building
                                && busy(ProductionCategory::Defense)
                    })
            {
                return Err("Finish or cancel production before transferring this factory");
            }
        }
        Ok(())
    }

    pub fn encode_harness_transfer_record(
        &self,
        owner: InternedId,
        entity_id: u64,
        recipient: InternedId,
        batch: u32,
        rules: &RuleSet,
    ) -> Result<CommandRecord, &'static str> {
        if self.session.current_house() != Some(owner) || self.session.watcher() {
            return Err("Transfer must originate from the local model");
        }
        self.validate_harness_transfer(owner, entity_id, recipient, rules)?;
        let mut record = records::encode_header_event(
            &self.session,
            &self.houses,
            owner,
            if batch == 0 {
                VERA_HARNESS_TRANSFER_OPCODE
            } else {
                VERA_HARNESS_BATCH_TRANSFER_OPCODE
            },
        )
        .ok_or("No active transfer source")?;
        record.payload_mut()[..8].copy_from_slice(&entity_id.to_le_bytes());
        record.payload_mut()[8] = self
            .houses
            .index_of(recipient)
            .and_then(|index| u8::try_from(index).ok())
            .ok_or("Invalid recipient")?;
        if batch != 0 {
            record.payload_mut()[9..13].copy_from_slice(&batch.to_le_bytes());
        }
        Ok(record)
    }

    /// Called only after production or placement succeeded. Use the issuing
    /// network source, not the construction yard's country or lobby row.
    pub(super) fn announce_harness_construction(&mut self, record: &CommandRecord) {
        use crate::rules::object_type::FactoryType;
        use crate::sim::command::{PlaceRecord, ProductionEvent, ProductionRecord};

        let Some((owner, inner)) =
            records::house_command_record(&self.session, &self.houses, record)
        else {
            return;
        };
        let kind = ProductionRecord::decode(&inner)
            .filter(|event| event.event == ProductionEvent::Produce)
            .map(|event| event.rtti)
            .or_else(|| PlaceRecord::decode(&inner).map(|event| event.rtti))
            .and_then(FactoryType::for_production_rtti);
        if kind == Some(FactoryType::BuildingType)
            && let Some(issuer) =
                command_sender_owner(&self.session, &self.houses, record.house_id())
            && self.can_harness_assist(issuer, owner)
            && let Some(house) = self.houses.get(&issuer)
        {
            self.sound_events.emit(SimSoundEvent::HarnessConstruction {
                owner,
                side: house.side_index(),
            });
        }
    }

    pub(super) fn apply_harness_transfer(
        &mut self,
        source: i8,
        event: HarnessTransferRecord,
        rules: &RuleSet,
        registry: Option<&crate::rules::overlay_types::OverlayTypeRegistry>,
        effects: &mut FrameEffects<'_>,
    ) -> Result<(), CommandRefusal> {
        let owner = command_sender_owner(&self.session, &self.houses, source)
            .ok_or(CommandRefusal::Other)?;
        let recipient = *self
            .houses
            .order()
            .get(usize::from(event.recipient))
            .ok_or(CommandRefusal::IllegalTarget)?;
        self.validate_harness_transfer(owner, event.entity_id, recipient, rules)
            .map_err(|_| CommandRefusal::Other)?;
        self.change_owner_impl(
            event.entity_id,
            recipient,
            rules,
            registry,
            effects,
            crate::sim::world::sim_house_ownership::OwnerChange::Gift,
        );
        let object = self
            .substrate
            .entities
            .get(event.entity_id)
            .filter(|object| object.owner() == recipient)
            .ok_or(CommandRefusal::Other)?;
        self.sound_events.emit(SimSoundEvent::HarnessTransfer {
            recipient,
            source,
            batch: event.batch,
            building: object.category() == EntityCategory::Structure,
        });
        Ok(())
    }
}
