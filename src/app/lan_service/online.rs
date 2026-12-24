//! Direct LAN and local Harness admission without discovery.

use crate::net::lan_messages::SessionScope;
use crate::net::reliable::{LanConnectionConfig, LanConnections};
use crate::net::udp::{LanUdpTransport, UdpBindConfig};
use std::net::{Ipv4Addr, SocketAddrV4};

use super::{LOBBY_RETRY_TIMING, LanService, PeerAdmission, PeerAdmissionRecord};

/// The admission every participant of a direct spawn derives from the same
/// launch (docs/en/spawn.md), in place of discovery and join/confirm: a shared
/// setup scope, one join/admission nonce pair per source, and the bound
/// remote sources. Only the local index differs between participants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectAdmission {
    pub(super) scope: SessionScope,
    /// The local source's pair, as carried by its control proofs.
    pub(super) local: PeerAdmission,
    /// Source 0's name and endpoint; `None` at the host itself.
    pub(super) host: Option<(String, SocketAddrV4)>,
    /// Every remote source: endpoint, name and that source's nonce pair.
    pub(super) peers: Vec<(SocketAddrV4, String, PeerAdmission)>,
}

impl DirectAdmission {
    /// `map` is the launcher's map file: participants keep it in their own
    /// directories, so its bytes, not its resolved path, are shared.
    pub fn derive(
        launch: &crate::skirmish_launch::SkirmishLaunchSession,
        seed: u32,
        peers: &[Option<SocketAddrV4>],
        map: &[u8],
    ) -> anyhow::Result<Self> {
        anyhow::ensure!(
            peers.len() == launch.humans.len()
                && launch.humans.len() >= 2
                && peers
                    .iter()
                    .enumerate()
                    .all(|(source, peer)| peer.is_none() == (source == launch.local_player_index)),
            "direct endpoints do not match the launch roster"
        );
        anyhow::ensure!(
            peers.iter().flatten().all(|peer| crate::net::udp::is_lan_peer(*peer.ip())),
            "Direct multiplayer requires loopback or LAN addresses."
        );
        // Hash the launch every participant shares, so a different map,
        // option or roster can never enter another participant's scope. It
        // also holds each player's own Terrain Deformation and Superweapon
        // Limit (`start_spawn_session`, which leaves the Building Production
        // Queue off), so players whose Options rules differ never share one
        // either.
        let mut shared = launch.clone();
        shared.local_player_index = 0;
        shared.selected_map_file = None;
        let mut digest = crate::util::sha256::Sha256::new();
        digest.update(b"VERA20k direct spawn\0");
        digest.update(&seed.to_le_bytes());
        let mut map_digest = crate::util::sha256::Sha256::new();
        map_digest.update(map);
        digest.update(&map_digest.finalize());
        digest.update(&serde_json::to_vec(&shared)?);
        let root = digest.finalize();
        let nonce = |label: &[u8], source: usize| {
            let mut digest = crate::util::sha256::Sha256::new();
            digest.update(&root);
            digest.update(label);
            digest.update(&(source as u32).to_le_bytes());
            let mut nonce = [0; 16];
            nonce.copy_from_slice(&digest.finalize()[..16]);
            // A zero nonce means "none" to the join owners.
            nonce[0] |= 1;
            nonce
        };
        let identity = |source| PeerAdmission {
            join_nonce: nonce(b"join", source),
            admission_nonce: nonce(b"admission", source),
        };
        let mut epoch = [0; 16];
        epoch.copy_from_slice(&root[..16]);
        epoch[0] |= 1;
        let remote = peers
            .iter()
            .enumerate()
            .filter_map(|(source, peer)| {
                Some((
                    *peer.as_ref()?,
                    launch.humans[source].name.clone(),
                    identity(source),
                ))
            })
            .collect();
        Ok(Self {
            // The first published revision; maps::poll never serves a
            // preadmitted service's scope.
            scope: SessionScope { epoch, revision: 1 },
            local: identity(launch.local_player_index),
            host: (launch.local_player_index != 0)
                .then(|| peers[0].map(|endpoint| (launch.humans[0].name.clone(), endpoint)))
                .flatten(),
            peers: remote,
        })
    }
}

impl LanService {
    /// A direct spawn's service: the LAN socket on the launcher's port with
    /// every participant already admitted. The alternate receive socket
    /// (retail 1236) carries no VERA traffic, so it takes an ephemeral port
    /// and never collides with another local participant.
    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    pub fn open_direct(
        local_port: u16,
        admission: &DirectAdmission,
        build_version: String,
    ) -> std::io::Result<Self> {
        // A launcher whose entire roster is on this machine has no remote
        // interface to serve. Keep both ends of such a direct game local.
        let local = !admission.peers.is_empty()
            && admission
                .peers
                .iter()
                .all(|(addr, _, _)| *addr.ip() == Ipv4Addr::LOCALHOST);
        let bind = if local {
            Ipv4Addr::LOCALHOST
        } else {
            Ipv4Addr::UNSPECIFIED
        };
        let transport = LanUdpTransport::bind(
            UdpBindConfig {
                primary: SocketAddrV4::new(bind, local_port),
                alternate: SocketAddrV4::new(bind, 0),
            },
            LanConnections::new(LanConnectionConfig::default(), LOBBY_RETRY_TIMING),
        )?;
        let mut service = Self::with_transport(transport, build_version);
        service.adopt_direct_admission(admission);
        Ok(service)
    }

    /// The setup state a completed discovery/join/confirm would have left.
    pub fn adopt_direct_admission(&mut self, admission: &DirectAdmission) {
        self.preadmitted = true;
        self.force_presence = true;
        self.setup_scope = Some(admission.scope);
        self.join_nonce = Some(admission.local.join_nonce);
        self.admission_nonce = Some(admission.local.admission_nonce);
        self.admitted_host = admission.host.clone();
        self.peer_admissions = admission
            .peers
            .iter()
            .map(|(endpoint, name, identity)| {
                (
                    *endpoint,
                    PeerAdmissionRecord::project(None, name.clone(), *identity),
                )
            })
            .collect();
    }

    /// The host may send GO once every guest's keepalive has arrived: each
    /// one is running and has admitted this host.
    pub fn direct_peers_heard(&self) -> bool {
        self.preadmitted
            && self
                .peer_admissions
                .values()
                .all(|record| record.heartbeat_sequence.is_some())
    }
}

pub fn online_peer_round_trips(lan_service: Option<&LanService>) -> Option<Vec<(u8, u32)>> {
    lan_service?
        .transport
        .as_ref()?
        .relay_peer_round_trips()
}
