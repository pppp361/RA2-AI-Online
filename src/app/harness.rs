//! Windowless direct LAN guest. The launcher owns a pair of pipes per seat. Only
//! committed, player-visible state crosses them. Rendering and the GUI
//! single-instance guard belong exclusively to the normal desktop process.

mod briefing;
mod command;
mod knowledge;
pub(crate) mod menu;
pub(crate) mod lobby;
mod messages;
mod peer;

use std::io::{BufRead, Read, Write};
use std::path::Path;
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, TrySendError, sync_channel};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use vera20k_core::play_cli::{LivePlayer, Request};

use super::external_launch::ExternalMatchResult;
use super::match_runtime::frame_pacer::LocalFramePacer;
use peer::{Peer, Step};

const MAX_LINE: u64 = 64 * 1024;

pub fn run() -> i32 {
    let (commands, input) = sync_channel(4);
    let (output, replies) = sync_channel(4);
    std::thread::spawn(move || {
        if let Err(error) = read_commands(std::io::stdin().lock(), commands) {
            eprintln!("harness input: {error}");
        }
    });
    let writer = std::thread::spawn(move || -> std::io::Result<()> {
        let mut stream = std::io::stdout().lock();
        for reply in replies {
            serde_json::to_writer(&mut stream, &reply)?;
            stream.write_all(b"\n")?;
            stream.flush()?;
        }
        Ok(())
    });
    let status = match play(input, &output) {
        Ok(result) => {
            let _ = output.try_send(json!({"event":"finished", "reason":result.as_str()}));
            0
        }
        Err(error) => {
            eprintln!("harness: {error:#}");
            let _ = output
                .try_send(json!({"event":"error", "fatal":true, "message":format!("{error:#}")}));
            1
        }
    };
    drop(output);
    if matches!(writer.join(), Ok(Ok(()))) {
        status
    } else {
        1
    }
}

fn read_commands(mut stream: impl BufRead, tx: SyncSender<String>) -> Result<()> {
    loop {
        let mut line = Vec::new();
        let n = stream
            .by_ref()
            .take(MAX_LINE + 1)
            .read_until(b'\n', &mut line)?;
        if n == 0 {
            return Ok(());
        }
        ensure!(
            n as u64 <= MAX_LINE && line.ends_with(b"\n"),
            "invalid or oversized command"
        );
        if tx.send(String::from_utf8(line)?).is_err() {
            return Ok(());
        }
    }
}

fn play(input: Receiver<String>, output: &SyncSender<Value>) -> Result<ExternalMatchResult> {
    let mut peer = Peer::open()?;
    let (max_orders, cooldown_ticks, full_map) = peer.player_settings();
    let mut check_host = Instant::now();
    let mut last_commit = Instant::now();
    let mut pacer = LocalFramePacer::default();
    let mut player = None;
    let mut pending = None;
    let mut resign = false;
    loop {
        if !resign && pending.is_none() {
            match input.try_recv() {
                Ok(line) => {
                    if matches!(serde_json::from_str::<Request>(&line), Ok(Request::Quit)) {
                        resign = true;
                    } else {
                        pending = Some(line);
                    }
                }
                Err(TryRecvError::Disconnected) => resign = true,
                Err(TryRecvError::Empty) => {}
            }
        }
        if check_host.elapsed() >= Duration::from_secs(1) {
            check_host = Instant::now();
            if Path::new("human.closed").exists() {
                ensure!(
                    player.is_some(),
                    "desktop exited before startup, see human/human.log"
                );
                return Ok(ExternalMatchResult::Disconnected);
            }
        }
        let limit = if player.is_some() { 45 } else { 120 };
        ensure!(
            last_commit.elapsed() < Duration::from_secs(limit),
            "no committed LAN frame in {limit}s"
        );
        let step = peer.advance(&mut pacer, resign)?;
        if !resign && let Some(update) = peer.take_messages(&step) {
            resign = !send(output, update)?;
        }
        match step {
            Step::Waiting => {
                // The UDP pump continues even when the model is thinking.
                std::thread::sleep(Duration::from_millis(2));
                continue;
            }
            Step::Finished(outcome) => return Ok(outcome),
            Step::Committed => {}
        }
        last_commit = Instant::now();
        if resign {
            continue;
        }
        if player.is_none() {
            let mut roster = peer.take_players();
            let rt = peer.runtime()?;
            let house = rt
                .simulation
                .session()
                .current_house()
                .context("guest has no house")?;
            let mut live =
                LivePlayer::with_limits(house, max_orders, cooldown_ticks).with_full_map(full_map);
            let observation = live.observe(rt);
            eprintln!("LAN guest ready at tick {}", observation.tick);
            let mut observation = serde_json::to_value(observation)?;
            briefing::observation(rt, house, &mut observation);
            let permissions = roster.permissions(rt, house);
            let players = roster.rows.take();
            if !send(
                output,
                json!({"event":"ready","schema":"vera20k.harness.v1","players":players,"observation":observation,
                       "permissions":permissions,"type_rules":knowledge::type_rules(rt)}),
            )? {
                resign = true;
                continue;
            }
            player = Some(command::Commander::new(
                live,
                roster,
                max_orders,
                cooldown_ticks,
                full_map,
            ));
        }
        if let Some(live) = player.as_mut()
            && let Some(events) = live.primary.battle_events(peer.runtime()?)
        {
            if !send(output, events)? {
                resign = true;
                continue;
            }
        }
        if let Some(line) = pending.take()
            && let Some(live) = player.as_mut()
        {
            let reply =
                if let Ok(request) = serde_json::from_str::<messages::MessageRequest>(&line) {
                    peer.send_message(request)
                } else {
                    live.handle(peer.runtime()?, &line)
                }
                .unwrap_or_else(|message| json!({"event":"error","fatal":false,"message":message}));
            resign = !send(output, reply)?;
        }
    }
}

/// A closed controller leaves the match. Backpressure alone is not consent
/// to surrender a running player's house.
fn send(output: &SyncSender<Value>, reply: Value) -> Result<bool> {
    match output.try_send(reply) {
        Ok(()) => Ok(true),
        Err(TrySendError::Disconnected(_)) => Ok(false),
        Err(TrySendError::Full(_)) => bail!("control pipe stalled"),
    }
}
