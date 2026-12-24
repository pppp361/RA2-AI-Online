//! Message types shared by the shell reducers and their offline fixtures.
//! This build has no Internet lobby worker or network client for these messages.

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use super::wire::{ChannelList, Envelope, MatchList};
use crate::ui::chat_translation::ChatReply;
use serde_json::Value;

pub enum MapIo {
    OfficialRulesPack {
        pin: Box<crate::rules::room_inis::OfficialRuleset>,
        mode: String,
        directory: Option<PathBuf>,
        downloaded: Option<Vec<u8>>,
    },
    ReadMapUpload {
        source: crate::map::source::TransferMapSource,
        digest: String,
        total: usize,
    },
    OfficialRulesChunk {
        version: String,
        digest: String,
        offset: usize,
    },
    MapChunk {
        resource: crate::map::source::TransferResource,
        seed_digest: String,
        digest: String,
        offset: usize,
        match_id: Option<String>,
    },
    UploadMapChunk {
        resource: crate::map::source::TransferResource,
        id: u64,
        digest: String,
        total: usize,
        offset: usize,
        bytes: Vec<u8>,
    },
    CachedMap {
        resource: crate::map::source::TransferResource,
        directory: PathBuf,
        digest: String,
        total: usize,
    },
    InstallMap {
        resource: crate::map::source::TransferResource,
        directory: PathBuf,
        digest: String,
        total: usize,
        bytes: Vec<u8>,
    },
}

pub enum Request {
    Map {
        transfer: u64,
        active: std::sync::Weak<()>,
        io: MapIo,
        completed: Sender<Request>,
    },
    OpenSession {
        attempt: u64,
        nickname: String,
        credential: Credential,
        changes: String,
    },
    Account {
        attempt: u64,
        request: crate::ui::wol_account::AccountRequest,
    },
    ForgetSignIn {
        name: String,
        sign_in_token: String,
    },
    Abandon,
    HoldMatch(Option<String>),
    AdoptSession {
        token: String,
        cursor: u64,
        resume: Option<(String, u64)>,
        watch: bool,
    },
    PollEvents,
    Channels(u32),
    Matches {
        refused_options: Option<u64>,
    },
    Command {
        id: u64,
        operation: &'static str,
        payload: Value,
    },
    Translate {
        id: u64,
        text: String,
        target: &'static str,
    },
}
pub enum Credential {
    Guest,
    GeneratedGuest,
    Password { password: String, remember: bool },
    Remembered(String),
}

pub enum Response {
    OfficialRulesPack {
        transfer: u64,
        pin: Box<crate::rules::room_inis::OfficialRuleset>,
        mode: String,
        pack: anyhow::Result<Option<crate::rules::room_inis::RoomIniPack>>,
    },
    MapUploadPrepared {
        transfer: u64,
        bytes: Vec<u8>,
    },
    MapChunk {
        transfer: u64,
        digest: String,
        total: usize,
        offset: usize,
        bytes: Vec<u8>,
        complete: bool,
    },
    MapUploaded {
        transfer: u64,
        completed: usize,
    },
    CachedMap {
        transfer: u64,
        loaded: Option<crate::map::source::LoadedTransferAsset>,
    },
    MapInstalled {
        transfer: u64,
        loaded: crate::map::source::LoadedTransferAsset,
    },
    MapFailure {
        transfer: u64,
        retryable: bool,
    },
    MapPending {
        transfer: u64,
    },
    Authenticated {
        attempt: u64,
        generated_guest: bool,
        player_id: String,
        nickname: String,
        motd: Option<String>,
        sign_in_token: Option<String>,
        lobby_visits: bool,
        campaign_rooms: bool,
        official_rulesets: bool,
    },
    LoginFailed {
        attempt: u64,
        code: u32,
    },
    UpgradeRequired {
        attempt: u64,
        message: Option<String>,
    },
    Outdated {
        message: Option<String>,
    },
    Channels(ChannelList),
    Matches {
        list: Option<MatchList>,
        refused_options: Option<u64>,
    },
    Event(Envelope),
    CommandCompleted {
        id: u64,
        operation: &'static str,
    },
    CommandFailed {
        id: u64,
        operation: &'static str,
        failure: CommandFailure,
    },
    Failure(&'static str),
    WatchListFailed,
    Offline,
    LobbyUnreachable,
    LobbyReachable,
    LobbyLost,
    SignInRefused {
        attempt: u64,
        message: String,
        bad_credential: bool,
    },
    AccountAnswered {
        attempt: u64,
        answer: Result<super::AccountSuccess, String>,
    },
    StartRejected {
        id: u64,
        retryable: bool,
    },
    Translated {
        id: u64,
        outcome: Result<ChatReply, TranslateFailure>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranslateFailure {
    Unavailable,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandFailure {
    Retryable,
    Rejected(u32),
    AlreadyFinished,
    InvalidOptions,
    StaleRevision,
}

impl CommandFailure {
    pub fn wol_code(self) -> u32 {
        match self {
            Self::Rejected(code) => code,
            _ => 0x8000_4005,
        }
    }
}
