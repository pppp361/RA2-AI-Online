//! Legacy status vocabulary shared with diagnostics, replay and presentation.
//! Direct LAN sessions never receive external clock, watcher or pause events.

use super::LiveCommandSession;
use crate::sim::world::NetworkInterruption;
use crate::util::time::Instant;
use vera20k_relay_protocol::{ClientLinkStats, OrderError, SpeedRefusal};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DeliveryCounters {
    pub link: Option<ClientLinkStats>,
    pub round_trips: u64,
    pub round_trip_total_ms: u64,
    pub round_trip_max_ms: u64,
    pub desync_frame: Option<u32>,
    pub started: bool,
    pub failure: Option<&'static str>,
}

#[derive(Debug, Clone, Copy)]
pub struct CommandDeliveryTrace {
    pub batch_id: u64,
    pub sent_at: Instant,
    pub assigned: Option<(u32, Instant)>,
    pub frame_received_at: Option<Instant>,
}

#[derive(Debug, Clone, Copy)]
pub struct SequencedTiming {
    pub frame: u32,
    pub received_at: Instant,
    pub frames_per_second: u16,
    pub clock_epoch: u64,
    pub turn_frames: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MultiplayerPauseStatus {
    pub available: bool,
    pub paused: bool,
    pub frame: u32,
    pub epoch: u64,
    pub pending: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NarrativeHold {
    Player,
    Host,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchSpeedChange {
    SlowedBy(i8),
    Normal,
    Refused(SpeedRefusal),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MatchSpeedStatus {
    pub available: bool,
    pub frames_per_second: u16,
    pub fastest: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchPauseChange {
    pub house: i8,
    pub paused: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchConnectionChange {
    pub house: i8,
    pub responding: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchLagChange {
    pub house: i8,
    pub behind: bool,
    pub own: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum SequencedError {
    #[error("online command history expired; reconnect to a new match")]
    HistoryExpired,
    #[error("online command timeline is invalid")]
    InvalidTimeline,
    #[error(
        "online simulation differs for house {house} at frame {frame}: \
         local {local:#010x}, remote {remote:#010x}"
    )]
    Desync {
        frame: u32,
        house: i8,
        local: u32,
        remote: u32,
    },
    #[error("online ordering service cannot recover this match")]
    Unavailable,
    #[error(
        "no answer from the online game server for ten minutes: this player's place in the match is gone"
    )]
    Absent,
    #[error("a player left before the online match started")]
    StartCancelled,
    #[error("the match ended after the game servers lost contact with each other")]
    FederationLost,
    #[error("online command queue is full")]
    QueueFull,
    #[error("this recording requires a compatible client")]
    NewerClientRequired,
    #[error(
        "this watcher's simulation differs from the players' at frame {frame}: \
         local {local:#010x}, players {remote:#010x}"
    )]
    WatchDesync { frame: u32, local: u32, remote: u32 },
    #[error("no answer from the online game server: watching ended")]
    WatchLost,
    #[error("the online ordering service refused this match: {0:?}")]
    Refused(OrderError),
}

impl SequencedError {
    pub fn interruption(&self) -> NetworkInterruption {
        match self {
            Self::Desync { .. } | Self::WatchDesync { .. } => NetworkInterruption::ScenariosDiffer,
            Self::QueueFull => NetworkInterruption::QueueFull,
            Self::NewerClientRequired => NetworkInterruption::NewerClientRequired,
            Self::Refused(OrderError::AgreementMismatch) => NetworkInterruption::StartMismatch,
            Self::StartCancelled => NetworkInterruption::StartCancelled,
            Self::FederationLost => NetworkInterruption::FederationLost,
            Self::HistoryExpired
            | Self::InvalidTimeline
            | Self::Unavailable
            | Self::Absent
            | Self::WatchLost
            | Self::Refused(_) => NetworkInterruption::ConnectionFailed,
        }
    }
}

// These queries deliberately match the values returned by a direct session.
// The caller retains the same types for older match reports and UI state.
impl LiveCommandSession {
    pub fn uses_sequenced_lockstep(&self) -> bool {
        false
    }
    pub fn take_lost_houses(&mut self) -> Vec<i8> {
        Vec::new()
    }
    pub fn take_speed_changes(&mut self) -> Vec<MatchSpeedChange> {
        Vec::new()
    }
    pub fn take_pause_changes(&mut self) -> Vec<MatchPauseChange> {
        Vec::new()
    }
    pub fn take_connection_changes(&mut self) -> Vec<MatchConnectionChange> {
        Vec::new()
    }
    pub fn take_lag_changes(&mut self) -> Vec<MatchLagChange> {
        Vec::new()
    }
    pub fn take_caught_up_in_pause(&mut self, _reached: bool, _current_frame: u32) -> bool {
        false
    }
    pub fn set_presentation_hidden(&mut self, _hidden: bool) {}
    pub fn has_terminal_network_error(&self) -> bool {
        false
    }
    pub fn committed_frontier(&self) -> u32 {
        0
    }
    pub fn record_tick_cost(&mut self, _cost: std::time::Duration) {}
    pub fn relay_frames_per_second(&self) -> Option<u16> {
        None
    }
    pub fn relay_slowed(&self) -> bool {
        false
    }
    pub fn delivery_counters(&self) -> Option<DeliveryCounters> {
        None
    }
    pub fn relay_head_frame(&self) -> Option<u32> {
        None
    }
    pub fn sequenced_timing(&self) -> Option<SequencedTiming> {
        None
    }
    pub fn command_delivery_traces(&self) -> impl Iterator<Item = &CommandDeliveryTrace> {
        std::iter::empty()
    }
    pub fn multiplayer_pause(&self) -> Option<MultiplayerPauseStatus> {
        None
    }
    pub fn request_multiplayer_pause(&mut self, _paused: bool) -> bool {
        false
    }
    pub fn match_speed(&self) -> Option<MatchSpeedStatus> {
        None
    }
    pub fn request_match_speed(&mut self, _frames_per_second: u16) -> bool {
        false
    }
    pub fn set_narrative_hold(&mut self, _hold: Option<NarrativeHold>) {}
    pub fn keep_running_for_exit(&mut self) {}
    pub fn begin_match_restore(&mut self) {}
    pub fn restoring_match(&self) -> bool {
        false
    }
    pub fn watching(&self) -> bool {
        false
    }
    pub fn watch_over(&self) -> bool {
        false
    }
    pub fn exit_requested(&self) -> bool {
        false
    }
    pub fn recovery_status(
        &self,
        _now_millis: u32,
        _current_frame: u32,
    ) -> Option<super::NetworkRecoveryStatus> {
        None
    }
}
