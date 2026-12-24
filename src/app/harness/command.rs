//! A model always sends under its own network identity. A delegated base
//! has its own observation handles, order budget and production queues.

use super::briefing::{self, Roster};
use crate::app::input::commands::issue_harness_order_for;
use crate::sim::command::CommandEnvelope;
use crate::sim::runtime::SimRuntime;
use serde::Deserialize;
use serde_json::{Value, json};
use vera20k_core::play_cli::LivePlayer;

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
enum Transfer {
    TransferAssets {
        recipient_seat: u16,
        objects: Vec<u64>,
    },
}

pub(super) struct Commander {
    pub primary: LivePlayer,
    human: Option<LivePlayer>,
    roster: Roster,
    transfer_batch: u32,
}

impl Commander {
    pub fn new(
        primary: LivePlayer,
        roster: Roster,
        max_orders: usize,
        cooldown: u32,
        full_map: bool,
    ) -> Self {
        // Seat 1 is the desktop even when the engine sorts Houses by colour.
        let human = roster.owners.get(&1).map(|&owner| {
            LivePlayer::assisted(owner, max_orders, cooldown).with_full_map(full_map)
        });
        Self {
            primary,
            human,
            roster,
            transfer_batch: 0,
        }
    }

    fn transfer(
        &mut self,
        rt: &mut SimRuntime,
        recipient_seat: u16,
        objects: &[u64],
    ) -> Result<Value, String> {
        let issuer = self.primary.owner();
        let &recipient = self
            .roster
            .owners
            .get(&recipient_seat)
            .ok_or("No player at this seat.")?;
        let sim = &rt.simulation;
        let session = sim.session();
        if !session.execution_topology().is_lockstep()
            || session.watcher()
            || session.input_locked()
            || !sim.can_harness_transfer_to(issuer, recipient)
        {
            return Err("Transfer requires host permission and a live, allied teammate at the selected seat.".into());
        }
        let tick = session.tick();
        // One transfer_assets request can produce several independently
        // accepted records, even across network packets.
        let batch = if objects.len() > 1 {
            self.transfer_batch = self.transfer_batch.wrapping_add(1).max(1);
            self.transfer_batch
        } else {
            0
        };
        let mut reply = self.primary.transfer(rt, objects, |rt, id| {
            let sim = &mut rt.simulation;
            let record = sim
                .encode_harness_transfer_record(issuer, id, recipient, batch, &rt.resources.rules)
                .map_err(|e| e.to_string())?;
            if !sim.issue_local_command(CommandEnvelope::synchronized(record, tick)) {
                return Err("Local command queue refused the transfer.".into());
            }
            Ok(())
        })?;
        reply["recipient_seat"] = json!(recipient_seat);
        Ok(reply)
    }

    pub fn handle(&mut self, rt: &mut SimRuntime, line: &str) -> Result<Value, String> {
        let mut packet: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
        let body = packet.as_object_mut().ok_or("Expected a command object.")?;
        let assisted = match body.remove("base") {
            None => false,
            Some(Value::String(s)) if s == "self" => false,
            Some(Value::String(s)) if s == "human" => true,
            _ => return Err("Choose base self or human.".into()),
        };
        if body.get("cmd").and_then(Value::as_str) == Some("transfer_assets") {
            if assisted {
                return Err("Only assets of your own base may be transferred.".into());
            }
            let Transfer::TransferAssets {
                recipient_seat,
                objects,
            } = serde_json::from_value(packet).map_err(|e| e.to_string())?;
            return self.transfer(rt, recipient_seat, &objects);
        }
        let issuer = self.primary.owner();
        let player = if assisted {
            self.human
                .as_mut()
                .filter(|human| rt.simulation.can_harness_assist(issuer, human.owner()))
                .ok_or(
                    "Human base unavailable. Requires host permission and a living human teammate.",
                )?
        } else {
            &mut self.primary
        };
        let owner = player.owner();
        let mut reply = if packet["cmd"] == "repack_mcv" {
            #[derive(Deserialize)]
            #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
            enum Repack {
                RepackMcv { building: u64, x: u16, y: u16 },
            }
            let Repack::RepackMcv { building, x, y } =
                serde_json::from_value(packet).map_err(|e| e.to_string())?;
            player.repack_mcv(
                rt,
                building,
                (x, y),
                crate::app::input::commands::repack_harness_mcv,
            )?
        } else if packet["cmd"] == "super_weapons" {
            let query = serde_json::from_value(packet).map_err(|e| e.to_string())?;
            briefing::query(rt, owner, query)
        } else {
            player.handle(rt, &packet.to_string(), |rt, command| {
                issue_harness_order_for(rt, owner, command)
            })?
        };
        if reply["event"] == "state" {
            briefing::observation(rt, owner, &mut reply["observation"]);
            reply["permissions"] = self.roster.permissions(rt, issuer);
        }
        if assisted {
            reply["base"] = json!("human");
        }
        Ok(reply)
    }
}
