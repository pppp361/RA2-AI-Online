//! The IPv4 socket pair of UDPInterfaceClass (`0x007B30B0`, `0x007B3450`,
//! `0x007B3AA0`): it queues raw datagram attempts and adds/checks their
//! four-byte UDP checksum. All packets go directly to local peers.
//! Reliable queues and endpoint identity stay in LanConnections, global
//! messages in GlobalChannel.
//!
//! Global messages admit unknown sources; private messages require an admitted
//! peer roster. Residual: router/localhost rewriting, native self-source
//! filtering, spare sockets and platform socket-buffer tuning are not ported.

// Outside data reaches this module: it refuses bad input, never panics.
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::panic, clippy::unreachable)
)]

use std::collections::VecDeque;
use std::io;
use std::net::UdpSocket;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle, Thread};
use std::time::Duration;

// Public wire types remain available for reading legacy match metadata.
pub use vera20k_relay_protocol::{
    CertificatePacing, MAX_PEERS as RELAY_MAX_PEERS, OrderingCertificate, Ticket as RelayTicket,
    WatchTicket as RelayWatchTicket, peer_endpoint as relay_peer_endpoint,
};

#[cfg(any(test, feature = "test-support"))]
pub mod test_support {
    use std::net::{Ipv4Addr, UdpSocket};

    /// Returns once every datagram this thread has already sent over loopback can be
    /// read. macOS delivers them on a kernel thread after `send_to` has returned, so a
    /// read straight after a send usually finds nothing yet. A step in a test's
    /// loop counts as 16 ms of match time but takes microseconds, so when a busy CI
    /// machine stalls that thread, a whole loop can pass before its packets land.
    /// Delivery keeps its order: once a datagram sent now comes back, the earlier ones
    /// have arrived.
    pub fn settle_loopback() {
        thread_local! {
            static PROBE: UdpSocket = {
                let probe = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
                probe.connect(probe.local_addr().unwrap()).unwrap();
                // A debug build on a loaded CI machine can stall for many seconds.
                probe
                    .set_read_timeout(Some(std::time::Duration::from_secs(120)))
                    .unwrap();
                probe
            };
        }
        PROBE.with(|probe| {
            probe.send(&[0]).unwrap();
            // Only a wait: if the probe is ever lost, the step carries on without it.
            let _ = probe.recv(&mut [0]);
        });
    }
}

use super::global::{
    GLOBAL_HEADER_LEN, GlobalChannel, GlobalConfig, GlobalDestination, GlobalMessage,
    GlobalReceiveError, with_port_override,
};
use super::lan_messages::{SessionScope, ingame::LoadingProgressMessage};
use super::reliable::{LanConnections, ReceiveError, ReceivedMessage, udp_checksum};

/// One address policy for human LAN games, local model seats and direct
/// launches. Wildcard binds and discovery broadcasts are handled separately.
pub fn is_lan_peer(ip: Ipv4Addr) -> bool {
    ip.is_loopback() || ip.is_private() || ip.is_link_local()
}

fn require_lan_destination(endpoint: SocketAddrV4) -> io::Result<()> {
    if is_lan_peer(*endpoint.ip()) || endpoint.ip().is_broadcast() {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "仅允许本机和局域网地址",
        ))
    }
}

/// Original UDP port data at841F30/841F38. The alternate socket is a separate
/// receive path; it does not change the default destination port.
pub const DEFAULT_LAN_PORT: u16 = 1234;
pub const DEFAULT_ALTERNATE_PORT: u16 = 1236;
/// Original recvfrom7B3EDD supplies a640-byte datagram buffer.
pub const UDP_DATAGRAM_CAPACITY: usize = 640;
pub(super) const CHECKSUM_LEN: usize = 4;
// VERA physical scheduling only: leave the guard between bounded receive
// passes, even when peers continuously replenish the socket. No extra inbox.
const IO_PUMP_RECEIVE_BUDGET: usize = 256;
const IO_PUMP_INTERVAL: Duration = Duration::from_millis(6);
// VERA-only match boundary, outside the native checksum/connection codec: the
// magic and the encoded `SessionScope` come before the checksum.
// Scope admission precedes every global/private ACK, sequence and receive cache.
pub(super) const LAN_SCOPE_MAGIC: &[u8; 4] = b"VLS\x01";
pub(super) const LAN_SCOPE_HEADER_LEN: usize = LAN_SCOPE_MAGIC.len() + SessionScope::LEN;
// Set once a panic ends the game (`stop_io_after_crash`).
static GAME_CRASHED: AtomicBool = AtomicBool::new(false);

/// The game is ending with a panic: from now on no I/O worker sends or
/// receives for it. The crash box can stay up for as long as nobody clicks
/// it. LAN peers then see a closed game.
pub fn stop_io_after_crash() {
    GAME_CRASHED.store(true, Ordering::Release);
}

/// One admitted route progresses from the existing global loading channel to
/// private gameplay. Loading peers may finish on different service passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LanScopeState {
    Prepared(SessionScope),
    ContinuationLoading(SessionScope),
    Active(SessionScope),
}

impl LanScopeState {
    fn scope(self) -> SessionScope {
        match self {
            Self::Prepared(scope) | Self::ContinuationLoading(scope) | Self::Active(scope) => scope,
        }
    }

    fn outgoing(self) -> Option<SessionScope> {
        match self {
            Self::Prepared(_) => None,
            Self::ContinuationLoading(scope) | Self::Active(scope) => Some(scope),
        }
    }
}

#[derive(Debug)]
struct RetiredLanReceipts {
    scope: SessionScope,
    received: Vec<GlobalMessage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UdpBindConfig {
    pub primary: SocketAddrV4,
    pub alternate: SocketAddrV4,
}

impl Default for UdpBindConfig {
    fn default() -> Self {
        Self {
            primary: SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, DEFAULT_LAN_PORT),
            alternate: SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, DEFAULT_ALTERNATE_PORT),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UdpChannel {
    Primary,
    Alternate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UdpIoOperation {
    Send,
    Receive,
}

#[derive(Debug)]
pub struct UdpIoFailure {
    pub channel: UdpChannel,
    pub operation: UdpIoOperation,
    pub error: io::Error,
}

/// Facts from one nonblocking service pass. Malformed/unknown packets are
/// discarded without growing a diagnostic queue. The session's wait/recovery
/// owner decides what to do with I/O and retry diagnostics. Native interface
/// virtual+0x24 (7B25E0) clears SO_ERROR; it does not close the socket. A dropped
/// WouldBlock send remains owned by the reliable queue and may be retried there.
#[derive(Debug, Default)]
pub struct UdpServiceReport {
    pub received_datagrams: usize,
    pub sent_datagrams: usize,
    pub malformed_datagrams: usize,
    pub rejected_connections: usize,
    pub last_rejection: Option<ReceiveError>,
    pub rejected_global: usize,
    pub last_global_rejection: Option<GlobalReceiveError>,
    pub discarded_global_sends: usize,
    pub send_would_block: usize,
    pub failed_peer: Option<i32>,
    pub first_io_error: Option<UdpIoFailure>,
}

impl UdpServiceReport {
    /// Manager541820 fails its service result on discarded global sends or
    /// a failed private peer. I/O diagnostics have their separate consumers.
    pub fn delivery_failed(&self) -> bool {
        self.discarded_global_sends != 0 || self.failed_peer.is_some()
    }

    /// Same first-I/O-error/last-rejection policy for worker passes and a live poll.
    pub(crate) fn accumulate(&mut self, next: Self) {
        self.received_datagrams += next.received_datagrams;
        self.sent_datagrams += next.sent_datagrams;
        self.malformed_datagrams += next.malformed_datagrams;
        self.rejected_connections += next.rejected_connections;
        self.rejected_global += next.rejected_global;
        self.discarded_global_sends += next.discarded_global_sends;
        self.send_would_block += next.send_would_block;
        if next.last_rejection.is_some() {
            self.last_rejection = next.last_rejection;
        }
        if next.last_global_rejection.is_some() {
            self.last_global_rejection = next.last_global_rejection;
        }
        if next.failed_peer.is_some() {
            self.failed_peer = next.failed_peer;
        }
        if self.first_io_error.is_none() {
            self.first_io_error = next.first_io_error;
        }
    }
}

/// The global queue and its pending service failure read under one I/O-owner
/// lock, for the LAN setup drain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlobalTransportObservation {
    pub queued_sends: usize,
    pub response_time: u32,
    pub pending_delivery_failure: bool,
}

#[derive(Debug)]
struct PendingDatagram {
    endpoint: SocketAddrV4,
    bytes: [u8; UDP_DATAGRAM_CAPACITY],
    length: usize,
    failed_attempts: u8,
}

// VERA adaptation: native retains a failing head forever (7B3D8B..7B3DB0) and
// grows without a cap (7B20E0). One unreachable destination, such as a dead
// peer or a forged source an ACK answers, would then stall every later send.
// A head is retired like WouldBlock after this many failed attempts.
const MAX_HEAD_ATTEMPTS: u8 = 8;
// Twice native7B20E0's 128 pooled slots; past this a new raw attempt is
// retired like WouldBlock, and its reliable owner may retry it.
const MAX_PENDING_DATAGRAMS: usize = 256;

/// Winsock7B23B0/UDP7B3AA0 owns attempts independently of reliable messages.
/// Only this FIFO owns retained wire bytes.
#[derive(Debug, Default)]
struct UdpSendQueue {
    pending: VecDeque<PendingDatagram>,
}

impl UdpSendQueue {
    fn send(
        &mut self,
        mut endpoint: SocketAddrV4,
        frame: &[u8],
        lan_scope: Option<SessionScope>,
        channel: UdpChannel,
        report: &mut UdpServiceReport,
        send: &mut impl FnMut(&[u8], SocketAddrV4) -> io::Result<usize>,
    ) {
        // All raw datagrams enter the FIFO here, including ACKs and terminal
        // messages. Reject outside addresses before they can delay valid peers.
        if let Err(error) = require_lan_destination(endpoint) {
            record_io_error(report, channel, UdpIoOperation::Send, error);
            return;
        }
        let scope_len = if lan_scope.is_some() {
            LAN_SCOPE_HEADER_LEN
        } else {
            0
        };
        if frame.len() > UDP_DATAGRAM_CAPACITY - CHECKSUM_LEN - scope_len {
            record_io_error(
                report,
                channel,
                UdpIoOperation::Send,
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "connection frame exceeds UDP datagram capacity",
                ),
            );
            return;
        }
        //7B3C5B..7B3C75 substitutes1234 only for a zero destination port.
        if channel == UdpChannel::Primary && endpoint.port() == 0 {
            endpoint.set_port(DEFAULT_LAN_PORT);
        }
        let mut bytes = [0; UDP_DATAGRAM_CAPACITY];
        if let Some(scope) = lan_scope {
            bytes[..LAN_SCOPE_MAGIC.len()].copy_from_slice(LAN_SCOPE_MAGIC);
            bytes[LAN_SCOPE_MAGIC.len()..LAN_SCOPE_HEADER_LEN].copy_from_slice(&scope.encode());
        }
        bytes[scope_len..scope_len + CHECKSUM_LEN]
            .copy_from_slice(&udp_checksum(frame).to_le_bytes());
        bytes[scope_len + CHECKSUM_LEN..scope_len + CHECKSUM_LEN + frame.len()]
            .copy_from_slice(frame);
        if self.pending.len() < MAX_PENDING_DATAGRAMS {
            self.pending.push_back(PendingDatagram {
                endpoint,
                bytes,
                length: scope_len + CHECKSUM_LEN + frame.len(),
                failed_attempts: 0,
            });
        } else {
            report.send_would_block += 1;
        }
        //7B24A6..7B24B9 synchronously dispatches one write callback. An older
        //retained head is attempted first; the newly admitted block can wait.
        self.service(channel, report, send);
    }

    fn service(
        &mut self,
        channel: UdpChannel,
        report: &mut UdpServiceReport,
        send: &mut impl FnMut(&[u8], SocketAddrV4) -> io::Result<usize>,
    ) {
        let Some(head) = self.pending.front_mut() else {
            return;
        };
        //Each native FD_WRITE callback7B3BA8..7B3EB8 attempts one head only.
        //Every non--1 result retires it, without checking the returned length.
        match send(&head.bytes[..head.length], head.endpoint) {
            Ok(_) => {
                self.pending.pop_front();
                report.sent_datagrams += 1;
            }
            //7B3D7F..7B3DFB also retires WSAEWOULDBLOCK. Reliable messages
            //remain in their separate owner until an ACK or failure.
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                self.pending.pop_front();
                report.send_would_block += 1;
            }
            //7B3D8B..7B3DB0 keeps the exact head for every other error,
            //including Interrupted. No later datagram overtakes it until it
            //exhausts its attempts.
            Err(error) => {
                record_io_error(report, channel, UdpIoOperation::Send, error);
                head.failed_attempts += 1;
                if head.failed_attempts == MAX_HEAD_ATTEMPTS {
                    self.pending.pop_front();
                    report.send_would_block += 1;
                }
            }
        }
    }
}

/// Owns one socket pair and its reliable/global state through lobby,
/// loading and gameplay. The optional physical I/O worker moves with this value;
/// application decoding and simulation admission remain on the calling thread.
pub struct LanUdpTransport {
    io: Arc<Mutex<UdpIo>>,
    pump: Option<IoPump>,
}

#[derive(Debug)]
struct UdpIo {
    primary: UdpSocket,
    alternate: UdpSocket,
    primary_send: UdpSendQueue,
    alternate_send: UdpSendQueue,
    connections: LanConnections,
    global: GlobalChannel,
    broadcast_targets: Vec<SocketAddrV4>,
    lan_scope: Option<LanScopeState>,
    retired_lan_receipts: Option<RetiredLanReceipts>,
    pending_report: UdpServiceReport,
}

struct IoPump {
    stop: Arc<AtomicBool>,
    worker: JoinHandle<()>,
}

/// A short read of the existing I/O owner. Do not hold this guard across a
/// second transport access, application callback, JSON construction or file I/O.
pub struct UdpReadGuard<'a, T> {
    io: MutexGuard<'a, UdpIo>,
    project: fn(&UdpIo) -> &T,
}

impl<T> Deref for UdpReadGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        (self.project)(&self.io)
    }
}

/// Mutates the same owner and wakes its worker after releasing the guard.
pub struct UdpWriteGuard<'a, T> {
    io: Option<MutexGuard<'a, UdpIo>>,
    project: fn(&UdpIo) -> &T,
    project_mut: fn(&mut UdpIo) -> &mut T,
    wake: Option<Thread>,
}

impl<T> Deref for UdpWriteGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        (self.project)(self.io.as_ref().expect("live I/O guard"))
    }
}

impl<T> DerefMut for UdpWriteGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        (self.project_mut)(self.io.as_mut().expect("live I/O guard"))
    }
}

impl<T> Drop for UdpWriteGuard<'_, T> {
    fn drop(&mut self) {
        drop(self.io.take());
        if let Some(wake) = &self.wake {
            wake.unpark();
        }
    }
}

impl std::fmt::Debug for LanUdpTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let io = self.lock();
        f.debug_struct("LanUdpTransport")
            .field("primary", &ipv4_addr(&io.primary))
            .field("alternate", &ipv4_addr(&io.alternate))
            .field("background_io", &self.pump.is_some())
            .finish_non_exhaustive()
    }
}

impl LanUdpTransport {
    /// Bind remains synchronous for explicit/manual-clock core consumers.
    pub fn bind(config: UdpBindConfig, connections: LanConnections) -> io::Result<Self> {
        Ok(Self {
            io: Arc::new(Mutex::new(UdpIo::bind(config, connections)?)),
            pump: None,
        })
    }

    /// VERA scheduling adaptation, not a native background-thread claim.
    /// UDPInterface7B3AA0 services Windows read/write notifications on its
    /// caller; this worker preserves its queues/ACK/retry bodies during long
    /// Logic/render/capture work. The App injects its existing native wall
    /// bucket function, and only this worker samples it after taking the lock.
    /// Thread creation is fallible; failure leaves a synchronous transport.
    pub fn start_io_pump(&mut self, wall_bucket: fn() -> u32) -> io::Result<()> {
        if self.pump.is_some() {
            self.check_worker();
            return Ok(());
        }
        self.lock().pending_report = UdpServiceReport::default();
        let io = Arc::clone(&self.io);
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let worker = thread::Builder::new()
            .name("vera20k-udp-io".into())
            .spawn(move || {
                while !worker_stop.load(Ordering::Acquire) {
                    {
                        // Poisoned here means the game thread panicked with
                        // the lock held: the game is already ending.
                        let mut io = io.lock().expect("UDP I/O owner poisoned");
                        if worker_stop.load(Ordering::Acquire) {
                            break;
                        }
                        // Sampling before lock acquisition could time packets
                        // with a stale frame-start sample after contention.
                        io.background_pass(wall_bucket(), GAME_CRASHED.load(Ordering::Acquire));
                    }
                    // Scheduling request only; spurious/late wakes still
                    // recheck stop and resample the clock on the next pass.
                    thread::park_timeout(IO_PUMP_INTERVAL);
                }
            })?;
        self.pump = Some(IoPump { stop, worker });
        Ok(())
    }

    fn stop_io_pump(&mut self) {
        if let Some(pump) = self.pump.take() {
            pump.stop.store(true, Ordering::Release);
            pump.worker.thread().unpark();
            // Never join under the I/O mutex. The worker holds the only other
            // Arc and exits before the exact socket pair can be closed.
            if let Err(panic) = pump.worker.join() {
                if !thread::panicking() {
                    std::panic::resume_unwind(panic);
                }
            }
        }
    }

    /// A worker failure is fatal. Subsequent callers must not keep a stale
    /// set of sockets that nobody services.
    fn check_worker(&self) {
        if let Some(pump) = &self.pump {
            assert!(
                !pump.worker.is_finished(),
                "UDP I/O worker stopped unexpectedly"
            );
        }
    }

    fn lock(&self) -> MutexGuard<'_, UdpIo> {
        self.check_worker();
        self.io
            .lock()
            .expect("a thread panicked while holding the UDP I/O lock (see check_worker)")
    }

    fn wake(&self) {
        if let Some(pump) = &self.pump {
            pump.worker.thread().unpark();
        }
    }

    fn read<T>(&self, project: fn(&UdpIo) -> &T) -> UdpReadGuard<'_, T> {
        UdpReadGuard {
            io: self.lock(),
            project,
        }
    }

    fn write<T>(
        &mut self,
        project: fn(&UdpIo) -> &T,
        project_mut: fn(&mut UdpIo) -> &mut T,
    ) -> UdpWriteGuard<'_, T> {
        UdpWriteGuard {
            io: Some(self.lock()),
            project,
            project_mut,
            wake: self.pump.as_ref().map(|pump| pump.worker.thread().clone()),
        }
    }

    pub fn connections(&self) -> UdpReadGuard<'_, LanConnections> {
        self.read(|io| &io.connections)
    }

    pub fn connections_mut(&mut self) -> UdpWriteGuard<'_, LanConnections> {
        self.write(|io| &io.connections, |io| &mut io.connections)
    }

    pub fn global(&self) -> UdpReadGuard<'_, GlobalChannel> {
        self.read(|io| &io.global)
    }

    pub fn global_mut(&mut self) -> UdpWriteGuard<'_, GlobalChannel> {
        self.write(|io| &io.global, |io| &mut io.global)
    }

    /// Send a last notification on the current LAN scope
    /// before its owner resets the match. Unlike waking the I/O worker, this
    /// returns after each socket write has been attempted.
    pub fn send_terminal_global(
        &mut self,
        payload: &[u8],
        recipients: &[SocketAddrV4],
    ) -> io::Result<()> {
        let io = &mut *self.lock();
        let frame = io.global.terminal_frame(payload).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "terminal global payload is too long",
            )
        })?;
        let mut report = UdpServiceReport::default();
        for &endpoint in recipients {
            // This scope is closing. Pending traffic and a failed write to
            // one peer must not delay the last notification to another peer.
            send_frame(
                &io.primary,
                io.lan_scope.and_then(LanScopeState::outgoing),
                UdpChannel::Primary,
                &mut UdpSendQueue::default(),
                endpoint,
                &frame,
                &mut report,
            );
        }
        if report.sent_datagrams == recipients.len() {
            Ok(())
        } else {
            Err(report
                .first_io_error
                .map_or_else(|| io::ErrorKind::WouldBlock.into(), |failure| failure.error))
        }
    }

    /// Keep a terminal queue change paired with its service result even when
    /// the physical worker runs between the App's poll and admission decision.
    /// Leave the report for its ordinary consumer; this snapshot consumes none.
    pub fn global_observation(&self) -> GlobalTransportObservation {
        let io = self.lock();
        GlobalTransportObservation {
            queued_sends: io.global.queued_send_count(),
            response_time: io.global.mean_response_time(),
            pending_delivery_failure: io.pending_report.delivery_failed(),
        }
    }

    pub fn prepare_lan_scope(&mut self, scope: SessionScope) -> io::Result<()> {
        self.lock().prepare_lan_scope(scope)
    }

    pub fn set_lan_scope(&mut self, scope: SessionScope) -> io::Result<()> {
        self.lock().set_lan_scope(scope)
    }

    /// Start an admitted authored stage on a fresh datagram revision. Only
    /// exact final handoff receipts can elicit an ACK from the previous scope.
    pub fn advance_lan_stage_scope(
        &mut self,
        scope: SessionScope,
        receipts: Vec<GlobalMessage>,
    ) -> io::Result<SessionScope> {
        let mut io = self.lock();
        if io.lan_scope != Some(LanScopeState::Active(scope)) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "LAN stage handoff has no matching active scope",
            ));
        }
        let revision = scope.revision.checked_add(1).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "LAN stage revision exhausted")
        })?;
        let next = SessionScope { revision, ..scope };
        io.reset_session();
        io.lan_scope = Some(LanScopeState::ContinuationLoading(next));
        if !receipts.is_empty() {
            io.retired_lan_receipts = Some(RetiredLanReceipts {
                scope,
                received: receipts,
            });
        }
        Ok(next)
    }

    pub fn lan_scope(&self) -> Option<SessionScope> {
        self.lock().lan_scope()
    }

    pub fn clear_lan_scope(&mut self) {
        self.lock().clear_lan_scope();
    }

    pub fn primary_addr(&self) -> io::Result<SocketAddrV4> {
        self.lock().primary_addr()
    }
    pub fn alternate_addr(&self) -> io::Result<SocketAddrV4> {
        self.lock().alternate_addr()
    }
    pub fn retry_timing(&self) -> super::reliable::RetryTiming {
        self.lock().retry_timing()
    }
    pub fn clear_pending_sends(&mut self) {
        self.lock().clear_pending_sends();
    }
    pub fn reset_session(&mut self) {
        self.lock().reset_session();
    }
    pub fn set_broadcast_targets(&mut self, targets: &[SocketAddrV4]) -> io::Result<()> {
        self.lock().set_broadcast_targets(targets)
    }
    pub fn response_time(&self) -> u32 {
        self.lock().response_time()
    }
    pub fn reset_response_time(&mut self, clear: bool) {
        self.lock().reset_response_time(clear);
    }
    pub fn set_retry_timing(
        &mut self,
        timing: super::reliable::RetryTiming,
        apply_to_global: bool,
    ) {
        self.lock().set_retry_timing(timing, apply_to_global);
    }

    /// Quiesce the worker and give terminal queued control one physical service
    /// pass before the caller drops these same sockets. A wake-only `service`
    /// can lose its final attempt when Drop stops the worker first.
    /// Sample the fresh wall bucket under the I/O lock, after the worker joins.
    /// This is a bounded attempt, not an ACK drain or a change to retry policy;
    /// ordinary Drop still discards unsent traffic without sampling a clock.
    pub fn service_before_close(&mut self, wall_bucket: fn() -> u32) -> UdpServiceReport {
        self.stop_io_pump();
        let mut io = self.lock();
        let report = io.service(wall_bucket(), IO_PUMP_RECEIVE_BUDGET);
        io.pending_report.accumulate(report);
        std::mem::take(&mut io.pending_report)
    }

    /// In worker mode, the caller's now may predate lengthy Logic/render work.
    /// Never apply it to I/O state. Wake the sole physical service owner and
    /// consume its aggregate once; manual-clock consumers retain exact service.
    pub fn service(&mut self, now_ticks: u32) -> UdpServiceReport {
        let mut io = self.lock();
        if self.pump.is_none() {
            return io.service(now_ticks, usize::MAX);
        }
        let report = std::mem::take(&mut io.pending_report);
        drop(io);
        self.wake();
        report
    }

    pub fn pop_received(&mut self) -> Option<ReceivedMessage> {
        let message = self.lock().pop_received();
        self.wake();
        message
    }

    pub fn pop_global_received(&mut self) -> Option<GlobalMessage> {
        let message = {
            let mut io = self.lock();
            if self.pump.is_some() {
                // The old App pop -> service -> pop loop retires a consumed
                // head before inspecting the next control. Physical service
                // is asynchronous now; keep that LOGICAL receive step here,
                // through the same owner, with no clock, I/O or new inbox.
                // Indexed loading consumption and every unconsumed entry keep
                // their original order. Manual service semantics stay native.
                io.global.retire_consumed();
            }
            io.pop_global_received()
        };
        self.wake();
        message
    }
}

impl Drop for LanUdpTransport {
    fn drop(&mut self) {
        self.stop_io_pump();
    }
}

// Older shell and replay paths still use these signatures. No relay state
// exists in the socket owner. Refuse admission even for a local proxy.
fn internet_disabled() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, "此版本仅支持本机和局域网对战")
}

impl LanUdpTransport {
    pub fn enable_relay(
        &mut self,
        _address: SocketAddrV4,
        _ticket: &[u8],
        _packet_key: [u8; 32],
        _payload_key: [u8; 32],
    ) -> io::Result<()> {
        Err(internet_disabled())
    }

    pub fn set_relay_gateway(&mut self, _origin: Option<String>) {}

    pub fn relay_ready(&self) -> bool {
        false
    }
    pub fn relay_source(&self) -> Option<u8> {
        None
    }
    pub fn relay_expires(&self) -> Option<u64> {
        None
    }
    pub fn relay_watch_delay(&self) -> Option<u32> {
        None
    }

    pub fn set_ordering_certificate(&mut self, _certificate: Vec<u8>) -> io::Result<()> {
        Err(internet_disabled())
    }

    pub fn set_federation_roster(&mut self, _roster: &[u8]) -> io::Result<()> {
        Err(internet_disabled())
    }

    pub fn renew_relay(
        &mut self,
        _address: SocketAddrV4,
        _ticket: &[u8],
        _key: [u8; 32],
        _payload_key: [u8; 32],
    ) -> io::Result<()> {
        Err(internet_disabled())
    }

    pub fn retire_relay(&mut self) {}
    pub fn relay_retirement_pending(&self) -> bool {
        false
    }

    pub fn begin_relay_peer_probes(&mut self, _sources: &[u8]) -> io::Result<()> {
        Err(internet_disabled())
    }

    pub fn relay_peer_round_trips(&self) -> Option<Vec<(u8, u32)>> {
        None
    }
}

impl UdpIo {
    #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
    fn bind(_: UdpBindConfig, _: LanConnections) -> io::Result<Self> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "浏览器版仅支持单人游戏",
        ))
    }

    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    fn bind(config: UdpBindConfig, connections: LanConnections) -> io::Result<Self> {
        // The default listener binds 0.0.0.0 for discovery. Each packet
        // still passes the address check before decoding or acknowledging it.
        if [config.primary, config.alternate]
            .iter()
            .any(|addr| !addr.ip().is_unspecified() && !is_lan_peer(*addr.ip()))
            || connections
                .peers()
                .any(|(_, peer)| !is_lan_peer(*peer.ip()))
        {
            return Err(internet_disabled());
        }
        let primary = UdpSocket::bind(config.primary)?;
        primary.set_nonblocking(true)?;
        let alternate = UdpSocket::bind(config.alternate)?;
        alternate.set_nonblocking(true)?;
        let global = GlobalChannel::new(GlobalConfig::default(), connections.retry_timing());
        Ok(Self {
            primary,
            alternate,
            primary_send: UdpSendQueue::default(),
            alternate_send: UdpSendQueue::default(),
            connections,
            global,
            broadcast_targets: Vec::new(),
            lan_scope: None,
            retired_lan_receipts: None,
            pending_report: UdpServiceReport::default(),
        })
    }

    /// Bind the accepted GO/Type13 admission before loading. Bootstrap sends
    /// remain plain, while an already-active peer's exact-scoped global loading
    /// data/ACKs can be received. The application owns the scope and validates
    /// it inside loading progress too; no private traffic is admitted yet.
    fn prepare_lan_scope(&mut self, scope: SessionScope) -> io::Result<()> {
        if scope.epoch == [0; 16] || scope.revision == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid LAN match scope",
            ));
        }
        if let Some(current) = self.lan_scope {
            if current.scope() == scope {
                return Ok(());
            }
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "LAN match scope must be retired before replacement",
            ));
        }
        self.lan_scope = Some(LanScopeState::Prepared(scope));
        Ok(())
    }

    /// Promote the admitted route at install_gameplay before installing fresh
    /// private channels. Exact-scoped global loading may cross this boundary;
    /// plain private packets and ACKs never do. Existing raw attempts retain
    /// their original encoding, and reliable owners retain retry/sequence state.
    /// The scope is public session identity, not authentication or a secret.
    fn set_lan_scope(&mut self, scope: SessionScope) -> io::Result<()> {
        self.prepare_lan_scope(scope)?;
        self.lan_scope = Some(LanScopeState::Active(scope));
        self.retired_lan_receipts = None;
        Ok(())
    }

    fn lan_scope(&self) -> Option<SessionScope> {
        self.lan_scope.map(LanScopeState::scope)
    }

    /// Returning to discovery must not reframe a previous match's queued
    /// messages under an unscoped lobby or a later match. Reuse the same
    /// manager reset540A80/540B40; no second reliability history is introduced.
    fn clear_lan_scope(&mut self) {
        if self.lan_scope.is_some() {
            self.reset_session();
        }
    }

    fn primary_addr(&self) -> io::Result<SocketAddrV4> {
        ipv4_addr(&self.primary)
    }

    fn alternate_addr(&self) -> io::Result<SocketAddrV4> {
        ipv4_addr(&self.alternate)
    }

    /// Timing is manager state; constructing private peers after GO inherits
    /// the active settings instead of reinstating lobby defaults.
    fn retry_timing(&self) -> super::reliable::RetryTiming {
        self.connections.retry_timing()
    }

    /// Interface7B1D10 clears both raw send FIFOs. This does not reset the
    ///independent reliable/global owners or discard their pending messages.
    fn clear_pending_sends(&mut self) {
        self.primary_send.pending.clear();
        self.alternate_send.pending.clear();
    }

    /// Manager initialization540A80/540B40 begins a fresh outer lobby visit:
    /// discard private/global traffic and raw attempts, retaining this portable
    /// socket pair and its configured discovery targets.
    fn reset_session(&mut self) {
        self.clear_pending_sends();
        self.connections.reset();
        self.global.reset();
        self.lan_scope = None;
        self.retired_lan_receipts = None;
        self.pending_report = UdpServiceReport::default();
    }

    /// UDPInterface's target list7B2FF0/7B2F90. The caller explicitly chooses
    /// IPv4 LAN discovery targets; retail LAN's IPX broadcast is excluded.
    /// Preserve insertion order while avoiding duplicate wire broadcasts.
    fn set_broadcast_targets(&mut self, targets: &[SocketAddrV4]) -> io::Result<()> {
        // Validate the whole list before replacing a working configuration.
        for &target in targets {
            require_lan_destination(target)?;
        }
        self.primary.set_broadcast(!targets.is_empty())?;
        self.broadcast_targets.clear();
        for target in targets {
            if !self.broadcast_targets.contains(target) {
                self.broadcast_targets.push(*target);
            }
        }
        Ok(())
    }

    /// Manager542450 takes an unsigned maximum over private RTTs and its
    /// optional +50 channel; it never reads the primary +48 global channel.
    /// The optional channel is not represented by this direct-LAN transport.
    fn response_time(&self) -> u32 {
        self.connections
            .peers()
            .filter_map(|(id, _)| self.connections.mean_response_time(id))
            .fold(0, u32::max)
    }

    /// IPXManager::ResetResponseTime542EC0 forwards the caller's flag to
    /// private peers and always clears the primary-global history. Socket,
    /// raw datagram and reliable delivery ownership are unaffected.
    fn reset_response_time(&mut self, clear: bool) {
        self.connections.reset_response_time(clear);
        self.global.reset_response_time(true);
    }

    fn set_retry_timing(&mut self, timing: super::reliable::RetryTiming, apply_to_global: bool) {
        self.connections.set_timing(timing);
        if apply_to_global {
            self.global.set_timing(timing);
        }
    }

    /// One pass of the I/O worker (`start_io_pump`) at its own `now_ticks`.
    fn background_pass(&mut self, now_ticks: u32, crashed: bool) {
        if crashed {
            return;
        }
        let report = self.service(now_ticks, IO_PUMP_RECEIVE_BUDGET);
        self.pending_report.accumulate(report);
    }

    ///541820 drains received datagrams before servicing private connections.
    /// Ordinary private/global ACKs use primary UDP7B3C5B even when received on
    /// the alternate socket.48C2CB/53FEC3 select alternate only for manager+4C,
    /// the separate CDEF router connection; that connection is not owned here.
    /// Ordinary queued sends also use primary UDP7B3C5B. The connection
    /// owner alone decides retries, sequence order and peer failure identity.
    fn service(&mut self, now_ticks: u32, receive_budget: usize) -> UdpServiceReport {
        let mut report = UdpServiceReport::default();
        //Portable polling replaces Windows FD_WRITE notification timing.
        //Give each retained FIFO one write opportunity per pass; each later
        //enqueue still produces its native single-head synchronous attempt.
        service_send_queue(
            &self.primary,
            UdpChannel::Primary,
            &mut self.primary_send,
            &mut report,
        );
        service_send_queue(
            &self.alternate,
            UdpChannel::Alternate,
            &mut self.alternate_send,
            &mut report,
        );
        drain_socket(
            &self.primary,
            &self.primary,
            &mut self.primary_send,
            self.lan_scope,
            self.retired_lan_receipts.as_ref(),
            UdpChannel::Primary,
            &mut self.connections,
            &mut self.global,
            &self.broadcast_targets,
            receive_budget,
            &mut report,
        );
        drain_socket(
            &self.alternate,
            &self.primary,
            &mut self.primary_send,
            self.lan_scope,
            self.retired_lan_receipts.as_ref(),
            UdpChannel::Alternate,
            &mut self.connections,
            &mut self.global,
            &self.broadcast_targets,
            receive_budget,
            &mut report,
        );
        // Manager542197 services the global channel first, discarding failed
        // global sends through5402D0 while continuing every private channel.
        if !self.global.service(now_ticks, &mut |destination, frame| {
            send_global_frame(
                &self.primary,
                self.lan_scope.and_then(LanScopeState::outgoing),
                UdpChannel::Primary,
                &mut self.primary_send,
                destination,
                &self.broadcast_targets,
                frame,
                &mut report,
            );
        }) {
            report.discarded_global_sends = self.global.discard_failed_sends();
        }
        while self.global.pop_response_time().is_some() {}
        report.failed_peer = self.connections.service(now_ticks, &mut |endpoint, frame| {
            send_frame(
                &self.primary,
                self.lan_scope.and_then(LanScopeState::outgoing),
                UdpChannel::Primary,
                &mut self.primary_send,
                endpoint,
                frame,
                &mut report,
            );
        });
        report
    }

    fn pop_received(&mut self) -> Option<ReceivedMessage> {
        self.connections.pop_received()
    }

    fn pop_global_received(&mut self) -> Option<GlobalMessage> {
        self.global.pop_received()
    }
}

fn ipv4_addr(socket: &UdpSocket) -> io::Result<SocketAddrV4> {
    match socket.local_addr()? {
        SocketAddr::V4(address) => Ok(address),
        SocketAddr::V6(_) => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "LAN socket must be IPv4",
        )),
    }
}

fn drain_socket(
    socket: &UdpSocket,
    ack_socket: &UdpSocket,
    ack_queue: &mut UdpSendQueue,
    lan_scope: Option<LanScopeState>,
    retired_lan_receipts: Option<&RetiredLanReceipts>,
    channel: UdpChannel,
    connections: &mut LanConnections,
    global: &mut GlobalChannel,
    broadcast_targets: &[SocketAddrV4],
    receive_budget: usize,
    report: &mut UdpServiceReport,
) {
    // One extra byte distinguishes a full valid native buffer from an
    // oversized/truncated datagram on platforms whose recvfrom truncates.
    let mut bytes = [0; UDP_DATAGRAM_CAPACITY + 1];
    for _ in 0..receive_budget {
        let (length, source) = match socket.recv_from(&mut bytes) {
            Ok(packet) => packet,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) if cfg!(windows) && error.raw_os_error() == Some(10040) => {
                // Winsock recvfrom consumes/truncates an oversized datagram
                // with WSAEMSGSIZE, unlike POSIX's successful truncated read.
                // Both use the same safe malformed-packet rejection here.
                // learn.microsoft.com/windows/win32/api/winsock/nf-winsock-recvfrom
                report.received_datagrams += 1;
                report.malformed_datagrams += 1;
                continue;
            }
            Err(error) if cfg!(windows) && error.raw_os_error() == Some(10054) => {
                // WSAECONNRESET: Winsock reports the ICMP port-unreachable an
                // earlier sendto drew on this later recvfrom. No datagram was
                // read and the socket stays usable; the ones behind it follow.
                // learn.microsoft.com/windows/win32/api/winsock/nf-winsock-recvfrom
                record_io_error(report, channel, UdpIoOperation::Receive, error);
                continue;
            }
            Err(error) => {
                record_io_error(report, channel, UdpIoOperation::Receive, error);
                break;
            }
        };
        report.received_datagrams += 1;
        let SocketAddr::V4(source) = source else {
            report.malformed_datagrams += 1;
            continue;
        };
        if !is_lan_peer(*source.ip()) {
            report.malformed_datagrams += 1;
            continue;
        }
        let (datagram, received_scope) = {
            let datagram = &bytes[..length];
            if datagram.starts_with(LAN_SCOPE_MAGIC) {
                if lan_scope.is_none() {
                    // Retired match bytes never enter plain lobby receive state.
                    report.malformed_datagrams += 1;
                    continue;
                }
                if datagram.len() < LAN_SCOPE_HEADER_LEN + CHECKSUM_LEN
                    || datagram.len() > UDP_DATAGRAM_CAPACITY
                {
                    report.malformed_datagrams += 1;
                    continue;
                }
                let Some(scope) =
                    SessionScope::decode(&datagram[LAN_SCOPE_MAGIC.len()..LAN_SCOPE_HEADER_LEN])
                else {
                    report.malformed_datagrams += 1;
                    continue;
                };
                (&datagram[LAN_SCOPE_HEADER_LEN..], Some(scope))
            } else {
                (datagram, None)
            }
        };
        let Some((checksum, frame)) = datagram
            .split_first_chunk::<CHECKSUM_LEN>()
            .filter(|_| datagram.len() <= UDP_DATAGRAM_CAPACITY)
        else {
            report.malformed_datagrams += 1;
            continue;
        };
        let checksum = u32::from_le_bytes(*checksum);
        //7B3F82..7B3FB9 validates this before publishing to the manager.
        if checksum != udp_checksum(frame) {
            report.malformed_datagrams += 1;
            continue;
        }
        if let Some(scope) = received_scope
            && Some(scope) != lan_scope.map(LanScopeState::scope)
        {
            let acknowledged = retired_lan_receipts
                .filter(|retired| retired.scope == scope)
                .is_some_and(|retired| {
                    global.acknowledge_retired_receipt(
                        source,
                        frame,
                        &retired.received,
                        |destination, ack| {
                            send_global_frame(
                                ack_socket,
                                Some(scope),
                                UdpChannel::Primary,
                                ack_queue,
                                destination,
                                broadcast_targets,
                                ack,
                                report,
                            );
                        },
                    )
                });
            if !acknowledged {
                report.malformed_datagrams += 1;
            }
            continue;
        }
        //541820 demultiplexes the first word before private endpoint lookup;
        //otherwise discovery and Join from unknown sources never reach BB.
        let is_global = frame.get(..2).is_some_and(|bytes| {
            u16::from_le_bytes([bytes[0], bytes[1]]) == global.discriminator()
        });
        let admitted = match lan_scope {
            // No private connections belong to the new match until loading
            // installs gameplay. In particular a late old plain packet must
            // not initialize a fresh private receive sequence during loading.
            Some(LanScopeState::Prepared(_)) => is_global,
            Some(LanScopeState::ContinuationLoading(_)) => is_global && received_scope.is_some(),
            Some(LanScopeState::Active(scope)) if received_scope.is_none() => {
                // A peer may still be loading after we received its100. Its
                // retry stays plain until it promotes the same route. Only
                // reliable progress carrying the exact application scope may
                // reach global dedup/ACK here; never plain ACKs or commands.
                is_global
                    && frame.get(2) == Some(&0)
                    && frame.get(GLOBAL_HEADER_LEN..).is_some_and(|payload| {
                        LoadingProgressMessage::decode_scoped(payload, scope).is_ok()
                    })
            }
            _ => true,
        };
        if !admitted {
            report.malformed_datagrams += 1;
            continue;
        }
        if is_global {
            //7B4038..408C stores a zero-port endpoint and the recvfrom port
            //separately;5418FB passes that override to53FCB0.
            let endpoint = SocketAddrV4::new(*source.ip(), 0);
            if let Err(error) =
                global.receive(endpoint, source.port(), frame, &mut |destination, ack| {
                    send_global_frame(
                        ack_socket,
                        received_scope,
                        UdpChannel::Primary,
                        ack_queue,
                        destination,
                        broadcast_targets,
                        ack,
                        report,
                    );
                })
            {
                report.rejected_global += 1;
                report.last_global_rejection = Some(error);
            }
        } else if let Err(error) = connections.receive(source, frame, &mut |endpoint, ack| {
            send_frame(
                ack_socket,
                received_scope,
                UdpChannel::Primary,
                ack_queue,
                endpoint,
                ack,
                report,
            );
        }) {
            report.rejected_connections += 1;
            report.last_rejection = Some(error);
        }
    }
}

fn send_global_frame(
    socket: &UdpSocket,
    lan_scope: Option<SessionScope>,
    channel: UdpChannel,
    queue: &mut UdpSendQueue,
    destination: GlobalDestination,
    targets: &[SocketAddrV4],
    frame: &[u8],
    report: &mut UdpServiceReport,
) {
    match destination {
        GlobalDestination::Direct {
            endpoint,
            port_override,
        } => {
            let endpoint = with_port_override(endpoint, port_override);
            send_frame(socket, lan_scope, channel, queue, endpoint, frame, report);
        }
        GlobalDestination::Broadcast { port_override } => {
            for &target in targets {
                let endpoint = with_port_override(target, port_override);
                send_frame(socket, lan_scope, channel, queue, endpoint, frame, report);
            }
        }
    }
}

fn send_frame(
    socket: &UdpSocket,
    lan_scope: Option<SessionScope>,
    channel: UdpChannel,
    queue: &mut UdpSendQueue,
    endpoint: SocketAddrV4,
    frame: &[u8],
    report: &mut UdpServiceReport,
) {
    queue.send(
        endpoint,
        frame,
        lan_scope,
        channel,
        report,
        &mut |bytes, endpoint| send_datagram(socket, bytes, endpoint),
    );
}

fn service_send_queue(
    socket: &UdpSocket,
    channel: UdpChannel,
    queue: &mut UdpSendQueue,
    report: &mut UdpServiceReport,
) {
    queue.service(channel, report, &mut |bytes, endpoint| {
        send_datagram(socket, bytes, endpoint)
    });
}

fn send_datagram(socket: &UdpSocket, bytes: &[u8], endpoint: SocketAddrV4) -> io::Result<usize> {
    let result = socket.send_to(bytes, endpoint);
    if let Err(error) = &result
        && error.kind() != io::ErrorKind::WouldBlock
    {
        //7B3DA4 ->7B25E0 clears SO_ERROR on the selected send socket. Keep
        //the original send error, independently of whether clearing succeeds.
        let _ = socket.take_error();
    }
    result
}

fn record_io_error(
    report: &mut UdpServiceReport,
    channel: UdpChannel,
    operation: UdpIoOperation,
    error: io::Error,
) {
    if report.first_io_error.is_none() {
        report.first_io_error = Some(UdpIoFailure {
            channel,
            operation,
            error,
        });
    }
}

#[cfg(all(test, tests_net))]
#[path = "udp_tests.rs"]
mod tests;

#[cfg(all(test, tests_net))]
mod close_tests {
    use super::*;
    use crate::net::lan_messages::{LanMessage, LanMessageKind, LanNamedMessage};
    use crate::net::reliable::{Delivery, LanConnectionConfig, RetryTiming};

    fn paused_bucket() -> u32 {
        0
    }

    fn closing_bucket() -> u32 {
        32
    }

    fn queued_departure() -> (LanUdpTransport, UdpSocket, UdpBindConfig, Vec<u8>) {
        let sink = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        sink.set_nonblocking(true).unwrap();
        let mut wire = LanUdpTransport::bind(
            UdpBindConfig {
                primary: SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0),
                alternate: SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0),
            },
            LanConnections::new(
                LanConnectionConfig::default(),
                RetryTiming {
                    retry_delta: 10,
                    max_retries: u32::MAX,
                    timeout: u32::MAX,
                },
            ),
        )
        .unwrap();
        let binds = UdpBindConfig {
            primary: wire.primary_addr().unwrap(),
            alternate: wire.alternate_addr().unwrap(),
        };
        wire.set_broadcast_targets(&[ipv4_addr(&sink).unwrap()])
            .unwrap();
        wire.start_io_pump(paused_bucket).unwrap();
        let payload = LanMessage::named(LanNamedMessage::Departure, "ClosingPeer")
            .unwrap()
            .as_bytes()
            .to_vec();
        assert!(wire.global_mut().send(
            &payload,
            GlobalDestination::BROADCAST,
            Delivery::Unreliable,
            0,
        ));
        // No worker scheduling interleaving can cross the retry gate at0.
        // The ordinary App service argument cannot override the worker clock.
        assert_eq!(wire.service(32).sent_datagrams, 0);
        assert_eq!(wire.global().queued_send_count(), 1);
        assert_eq!(
            sink.recv_from(&mut [0; UDP_DATAGRAM_CAPACITY])
                .unwrap_err()
                .kind(),
            io::ErrorKind::WouldBlock
        );
        (wire, sink, binds, payload)
    }

    #[test]
    fn final_service_attempts_departure_before_drop_from_the_original_socket() {
        let (mut wire, sink, binds, payload) = queued_departure();
        let timing = wire.retry_timing();
        let report = wire.service_before_close(closing_bucket);
        assert_eq!(report.sent_datagrams, 1);
        assert!(report.first_io_error.is_none());
        assert!(wire.pump.is_none());

        sink.set_nonblocking(false).unwrap();
        sink.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut datagram = [0; UDP_DATAGRAM_CAPACITY];
        let (length, source) = sink.recv_from(&mut datagram).unwrap();
        assert_eq!(source, SocketAddr::V4(binds.primary));
        let frame = &datagram[CHECKSUM_LEN..length];
        assert_eq!(
            u32::from_le_bytes(datagram[..CHECKSUM_LEN].try_into().unwrap()),
            udp_checksum(frame)
        );
        let mut decoded = GlobalChannel::new(GlobalConfig::default(), timing);
        decoded
            .receive(binds.primary, 0, frame, &mut |_, _| {
                panic!("unreliable Departure must not request an ACK")
            })
            .unwrap();
        let received = decoded.pop_received().unwrap();
        assert_eq!(received.payload, payload);
        let departure = LanMessage::decode(&received.payload).unwrap();
        assert_eq!(departure.kind(), LanMessageKind::Departure);
        assert_eq!(departure.name(), "ClosingPeer");

        drop(wire);
        let _primary = UdpSocket::bind(binds.primary).unwrap();
        let _alternate = UdpSocket::bind(binds.alternate).unwrap();
        sink.set_nonblocking(true).unwrap();
        assert_eq!(
            sink.recv_from(&mut datagram).unwrap_err().kind(),
            io::ErrorKind::WouldBlock,
            "terminal Drop must not make another attempt"
        );
    }

    #[test]
    fn ordinary_drop_discards_departure_and_releases_both_sockets() {
        let (wire, sink, binds, _) = queued_departure();
        drop(wire);
        let _primary = UdpSocket::bind(binds.primary).unwrap();
        let _alternate = UdpSocket::bind(binds.alternate).unwrap();
        assert_eq!(
            sink.recv_from(&mut [0; UDP_DATAGRAM_CAPACITY])
                .unwrap_err()
                .kind(),
            io::ErrorKind::WouldBlock
        );
    }
}
