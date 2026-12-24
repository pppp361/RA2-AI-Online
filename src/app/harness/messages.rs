//! Player-visible, out-of-band messages for one local guest. Nothing
//! here submits a simulation command or reads the desktop's keyboard input.

use serde_json::{Value, json};

use crate::app::lan_service::active_teammate_house;
use crate::app::match_runtime::{
    beacons::{self, Beacon, BeaconManager, BeaconTarget},
    network_match,
    session::MatchSession,
    sim_host::SimHost,
};
use crate::net::lan_messages::ingame::{BeaconMessage, BeaconRecord};
use crate::util::lepton::lepton_to_cell;

#[derive(serde::Deserialize, serde::Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub(super) enum Channel {
    #[default]
    All,
    Team,
}

/// Guest-only commands. Offline play_cli sessions have no chat transport.
#[derive(serde::Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum MessageRequest {
    SendChat {
        text: String,
        #[serde(default)]
        channel: Channel,
    },
    PlaceBeacon {
        x: u16,
        y: u16,
        text: Option<String>,
    },
    SetBeaconText {
        slot: usize,
        text: String,
    },
    RemoveBeacon {
        slot: usize,
    },
}

fn queue_chat(
    session: &mut MatchSession,
    host: &SimHost,
    text: &str,
    channel: Channel,
) -> Result<Value, String> {
    use crate::app::input::chat::{self, ChatTarget};
    let text = text.trim();
    if text.is_empty() || text.chars().any(char::is_control) {
        return Err("Chat needs one non-empty line without control characters".into());
    }
    let sim = &host.runtime().ok_or("No live match")?.simulation;
    let local = sim.session().current_house().ok_or("No local player")?;
    let target = match channel {
        Channel::All => ChatTarget::All,
        Channel::Team => ChatTarget::Allies,
    };
    let (mut recipients, refused) = chat::route(session, host, &Default::default(), local, target)
        .ok_or("Chat is unavailable")?;
    if matches!(channel, Channel::Team) {
        recipients.retain(|&source| active_teammate_house(session, host, source).is_some());
    }
    if refused || recipients.is_empty() {
        return Err("No eligible recipient for this channel".into());
    }
    // Use the real packet encoder's UTF-16 limit. The normal LAN send loop
    // otherwise silently drops an unencodable line.
    crate::net::lan_messages::LanMessage::in_game_chat("", 0, "", text)
        .map_err(|_| "Chat must fit in 111 UTF-16 units")?;
    chat::record_harness_chat(session, host, target, &recipients, text);
    session.request_chat(recipients, text.to_owned());
    Ok(json!({"event":"send_chat", "queued":true, "tick":sim.session().tick(), "channel":channel}))
}

fn label_units(text: &str) -> Result<Vec<u16>, String> {
    let units: Vec<_> = text.encode_utf16().collect();
    if text.trim().is_empty()
        || text.chars().any(char::is_control)
        || units.len() >= beacons::BEACON_TEXT_UNITS
    {
        return Err("Beacon text needs one non-empty line of at most 127 UTF-16 units".into());
    }
    Ok(units)
}

impl MessageRequest {
    pub(super) fn queue(
        self,
        session: &mut MatchSession,
        host: &SimHost,
        own: &mut BeaconManager,
    ) -> Result<Value, String> {
        // Validate the entire label before sending the placement (two LAN records).
        let (event, cell, requested_slot, label) = match self {
            Self::SendChat { text, channel } => return queue_chat(session, host, &text, channel),
            Self::PlaceBeacon { x, y, text } => (
                "place_beacon",
                Some((x, y)),
                None,
                text.as_deref().map(label_units).transpose()?,
            ),
            Self::SetBeaconText { slot, text } => (
                "set_beacon_text",
                None,
                Some(slot),
                Some(label_units(&text)?),
            ),
            Self::RemoveBeacon { slot } => ("remove_beacon", None, Some(slot), None),
        };
        let sim = &host.runtime().ok_or("No live match")?.simulation;
        let house = beacons::local_house_index(host).ok_or("No local player")?;
        let mode = sim.session().game_mode();
        if !beacons::feedback_mode(mode)
            || i8::try_from(house).is_err()
            || !session
                .network_connected_source_indices()
                .iter()
                .any(|&source| active_teammate_house(session, host, source).is_some())
        {
            return Err("Beacons require a connected, active teammate".into());
        }
        let slot = if let Some((x, y)) = cell {
            if !sim
                .resolved_terrain()
                .and_then(|t| t.cell(x, y))
                .is_some_and(|c| !c.outside_playfield)
            {
                return Err("Beacon cell is outside the playfield".into());
            }
            let coord = crate::app::input::beacon::cell_coord(host, (x, y));
            if let Some((_, slot)) = own.find_at(coord) {
                return Err(format!(
                    "Already marked at slot {slot}. Use set_beacon_text."
                ));
            }
            if !own.can_place(house) {
                return Err("All three slots full. Use remove_beacon on slot 0, 1 or 2.".into());
            }
            // Same placement, slot allocation and broadcast as a desktop click.
            // Headless has no HUD or audio sink.
            beacons::place_beacon(
                own,
                host,
                session,
                &mut Default::default(),
                mode,
                None,
                house,
                coord,
                None,
            );
            own.find_at(coord).ok_or("Beacon placement refused")?.1
        } else {
            let slot = requested_slot.ok_or("Missing beacon slot")?;
            if !own.iter().any(|(h, s, _)| (h, s) == (house, slot)) {
                return Err("No marker in that slot of your own beacons".into());
            }
            slot
        };
        // The native edit/delete paths broadcast only the selected local slot.
        own.clear_selection();
        own.set_selected(house, slot);
        if let Some(units) = label {
            beacons::edit_beacon_message(
                own,
                host,
                session,
                mode,
                Some(&units),
                BeaconTarget::Selected,
                true,
            );
        } else if cell.is_none() {
            beacons::delete_beacon(own, host, session, mode, BeaconTarget::Selected);
        }
        own.clear_selection();
        let active: Vec<_> = own.iter().map(|(_, s, b)| marker(s, b)).collect();
        Ok(
            json!({"event":event,"queued":true,"tick":sim.session().tick(),
                  "slot":slot,"own_beacons":active}),
        )
    }
}

#[derive(Default)]
pub(super) struct Inbox {
    beacons: BeaconManager,
    pending: Vec<(usize, Value)>,
    departed: std::collections::BTreeSet<usize>,
}

fn marker(slot: usize, beacon: &Beacon) -> Value {
    json!({
        "slot":slot,
        "x":lepton_to_cell(beacon.coord[0]),
        "y":lepton_to_cell(beacon.coord[1]),
        "text":String::from_utf16_lossy(beacon.label()).trim_end(),
    })
}

// Source indices are dense. The public seat is the original row, which
// may contain gaps or ordinary computers between Harness participants.
fn identify(session: &MatchSession, source: usize, mut event: Value) -> Option<Value> {
    let human = session.network_setup()?.humans.get(source)?;
    event["sender"] = json!(human.name);
    event["sender_seat"] = json!(u16::from(human.house_source_order(source)) + 1);
    Some(event)
}

impl Inbox {
    // The sending client's route already chose the recipients. Attribute
    // packets by admitted endpoint, never by the narrow name on the wire.
    pub(super) fn chat(&mut self, host: &SimHost, source: usize, text: String) {
        let text = text.trim_end();
        if let Some(rt) = host.runtime()
            && !text.is_empty()
        {
            self.pending.push((
                source,
                json!({
                    "kind":"chat", "tick":rt.simulation.session().tick(), "text":text,
                }),
            ));
        }
    }

    // A marker may only name the admitted sender's own House. Every
    // placement, deletion and label independently passes the team gate.
    fn target(
        session: &MatchSession,
        host: &SimHost,
        source: usize,
        house: i8,
        slot: i8,
    ) -> Option<(usize, usize)> {
        let house = usize::try_from(house).ok()?;
        if active_teammate_house(session, host, source)? != house {
            return None;
        }
        let slot = usize::try_from(slot).ok()?;
        if slot >= beacons::BEACONS_PER_HOUSE {
            return None;
        }
        Some((house, slot))
    }

    pub(super) fn beacon(
        &mut self,
        session: &MatchSession,
        host: &SimHost,
        source: usize,
        packet: BeaconMessage,
    ) {
        let (house, slot, coord) = match packet.record() {
            BeaconRecord::Placed { house, slot, coord } => (house, slot, Some(coord)),
            BeaconRecord::Deleted { house, slot } => (house, slot, None),
        };
        let Some((house, slot)) = Self::target(session, host, source, house, slot) else {
            return;
        };
        if let Some(coord) = coord {
            self.beacons.store(house, coord, Some(slot));
            self.changed(host, source, house, slot, "beacon_placed");
        } else {
            self.changed(host, source, house, slot, "beacon_removed");
            self.beacons
                .delete(BeaconTarget::Slot { house, slot }, None);
        }
    }

    pub(super) fn label(
        &mut self,
        session: &MatchSession,
        host: &SimHost,
        source: usize,
        house: i8,
        slot: i8,
        text: &[u16],
    ) {
        let Some((house, slot)) = Self::target(session, host, source, house, slot) else {
            return;
        };
        if self
            .beacons
            .set_text(BeaconTarget::Slot { house, slot }, Some(text))
            .is_some()
        {
            self.changed(host, source, house, slot, "beacon_text");
        }
    }

    fn changed(&mut self, host: &SimHost, source: usize, house: usize, slot: usize, kind: &str) {
        let Some(rt) = host.runtime() else { return };
        let Some((_, _, beacon)) = self
            .beacons
            .iter()
            .find(|(h, s, _)| (*h, *s) == (house, slot))
        else {
            return;
        };
        if !beacons::visible_to_player(host, house, beacon) {
            return;
        }
        let mut event = marker(slot, beacon);
        event["kind"] = json!(kind);
        event["tick"] = json!(rt.simulation.session().tick());
        self.pending.push((source, event));
    }

    pub(super) fn take_update(
        &mut self,
        session: &MatchSession,
        host: &SimHost,
        committed: bool,
    ) -> Option<Value> {
        // Deliver incoming chat during a network wait, but do not rebuild
        // the House projection on every idle transport pump.
        if !committed && self.pending.is_empty() {
            return None;
        }
        // A synchronized EXIT and a later transport close name the same seat.
        // Keep its original menu number, even with computer rows in between.
        if let (Some(setup), Some(rt)) = (session.network_setup(), host.runtime()) {
            let local = network_match::local_source(session);
            let sim = &rt.simulation;
            let connected = session.network_connected_source_indices();
            for source in 0..setup.humans.len() {
                if Some(source) == local || self.departed.contains(&source) {
                    continue;
                }
                let house = session
                    .network_source_owner(source)
                    .and_then(|name| sim.interner().get(&name))
                    .and_then(|id| sim.houses().get(&id));
                let lost = house.is_some_and(|h| h.is_defeated() || h.has_lost());
                if lost || house.is_some_and(|h| h.left_game()) || !connected.contains(&source) {
                    self.departed.insert(source);
                    self.pending.push((source,json!({"kind":"player_left","tick":sim.session().tick(),
                        "reason":if lost {"defeated"}else{"left"},"controller":if source==0 {"human"}else{"model"}})));
                }
            }
        }
        // A departure or alliance change retires just that player's points.
        // Two teammates may both use slot zero, even on the same cell.
        let source_of = |house| {
            let sim = &host.runtime()?.simulation;
            network_match::house_source(session, sim, i32::try_from(house).ok()?)
                .filter(|source| session.network_connected_source_indices().contains(source))
        };
        let hidden: Vec<_> = self
            .beacons
            .iter()
            .filter(|&(h, _, b)| !beacons::visible_to_player(host, h, b) || source_of(h).is_none())
            .map(|(house, slot, _)| BeaconTarget::Slot { house, slot })
            .collect();
        if hidden.is_empty() && self.pending.is_empty() {
            return None;
        }
        for target in hidden {
            self.beacons.delete(target, None);
        }
        let messages: Vec<_> = self
            .pending
            .drain(..)
            .filter_map(|(source, event)| identify(session, source, event))
            .collect();
        let beacons: Vec<_> = self
            .beacons
            .iter()
            .filter_map(|(house, slot, b)| identify(session, source_of(house)?, marker(slot, b)))
            .collect();
        Some(json!({"event":"communications", "messages":messages, "beacons":beacons}))
    }
}
