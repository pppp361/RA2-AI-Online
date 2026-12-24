# Local model matches and LAN transport

RA2 AI Online 1.0 uses the LAN and simulation code of VERA 0.4.9.
The [upstream networking specification](https://github.com/YuriPlanet/vera20k/blob/e7aa8bf0230425835d74643e2c38b6cd5cd0acb2/docs/en/Networking.md) records
the original design. This fork excludes Internet matchmaking, account sign-in,
gameplay relays and automatic updates. Check compatibility with other versions.

## Current production path

Each model session registers a slot and uses a one-time invitation. The host
selects the map and roster in Skirmish. The human player's Start click commits
the launch. Only selected models receive a dedicated headless game process.
The local processes negotiate over loopback TCP, exchange game commands over
UDP and use standard input and output for MCP control and observations.
See the [seat and permission guide](../../integrations/harness/README.md).

The desktop Network menu enters the LAN room. Its service handles discovery,
joining, options, roster and readiness. The GO handoff transfers the same
socket pair into the match. Retail's Network menu constructed the IPX
interface (`52E3D2`). This implementation uses IPv4 UDP, including limited
broadcast on port 1234. IPX wire compatibility is outside the protocol.

Direct peers must use loopback, private or link-local IPv4 addresses.
A virtual LAN can also route private addresses. The address check cannot
distinguish it from a physical LAN. Spawn files containing `[Relay]` or
`[Tunnel]` are rejected before the game reads any remote session details.

Room participants compare the game build, effective map and agreed rules
before accepting the start. The room uses logical map names. A drive, root,
`.` or `..` component or a Windows device name such as `CON` is invalid.
Games with two or more human players number their objects from one agreed start, so
a player whose game already ran the random-map dialog or an earlier match numbers
them as one just opened does; nothing new is exchanged, and older builds are
refused by the [build check](#build-check).
Fresh LAN matches also initialize local trigger variables from the
incoming map only. Unassigned values cannot carry over from a player's previous
match, including on generated maps with no local assignments. This includes a
co-op campaign's next mission and a retried mission, where the original game keeps
the previous mission's unassigned locals. Loading a save keeps its saved variables.

Authored LAN campaign stages take omitted `[SpecialFlags]` keys from
shared scenario defaults. A player's previous match can supply those defaults in
an offline campaign. Replays initialize ore queues with the flags recorded at
match start. The existing [build check](#build-check) covers mixed versions.

Each new LAN match also rebuilds mutable Rules from the frozen startup
sources and the room's current options. This includes the country/color choices
shown before loading and the Rules used for random-map agreement and generation.
A previous map's scalars or extra Types cannot become defaults for the next room.
Offline loads keep the original retaining reset. No packet changes are required;
mixed builds use the existing refusal, and a rollback restores the earlier retention.

Whether Ares plays in a match is decided from that same data: the rules, mode
and map, whether the selected mod loads `ares.mix`, and the player's
[Ares setting](ares.md#the-ares-setting), which the rules agreement covers where it
decides which game opens and a match's start where it decides whether Ares plays
([below](#room-rules)). With
**No mod** selected and the setting on Auto, the installation's `ares.mix` is ignored and
the game keeps the original archive order and INI readers. A selected mod
can load its own `ares.mix` or use the installation's copy; that game's INIs and
rules are read the Ares way. Without it Ares plays only
from Ares keys in the rules, mode or map, read the stock way ([Ares](ares.md)).
A game loading `ares.mix` adds one byte to the rules digest, so its digest differs
from the same files read without it; a game without it adds nothing.
Players on one build reach the same answer. Older builds, including those that
load an installed `ares.mix` with No mod selected, are refused by the existing
build check. A rollback restores that build's earlier selection and INI reading.
Ares needs no build feature; the retired `ares` feature's `false` is kept only in the
replay and save rules hash (`RuleSet::simulation_config_hash`).
Whether Phobos plays is decided from the same rules, mode and map
([the Phobos switch](phobos.md#the-phobos-switch)); the rules parts name the answer
and the player's launch setting (`settings.phobos`, `settings.ini.VERA.Phobos`), so
two games of one build either agree or are refused for their rules. Older builds
are refused by the build check.

Custom LAN rooms load a snapshot of the host's Rules, Art, match AI,
mode and applicable LANGRULE INIs. Resolved INI dependencies travel with the
snapshot. Other included resources must match locally. Required game and mod
assets still have to be installed. The game restores local INIs when leaving.
Direct launcher sessions and authored LAN campaigns retain their own selection.

Phobos `[$Include]` dependencies travel the same way in every build, and a
`$Inherits=` expansion enters the snapshot's effective digest. A released build
that expanded neither computes a different digest from the same mod, so a mixed
room refuses Start as a rules difference, and a rollback plays that build's own
expansion. Retail data carries neither key, so a retail room is unchanged.

A recording of a room match keeps its verified INI snapshot, compressed, in
the replay startup. Playback verifies and binds it before loading the map,
including on an offline installation whose personal files have been restored.
Recordings made before room INI sharing keep their original startup behavior.

The rules agreement is one digest of the process's rules sources
(`ProcessAssets::multiplayer_rules_digest`). With **No mod** selected, the
optional `langrule.ini` is neither loaded nor included in agreement or changed-file
checks, even when it comes from a language archive. Selected mods retain that
layer and compare it. Translated `.csf` text still loads. Mixed builds are refused
by the existing build check; a rollback restores that build's LANGRULE selection.
The agreement also covers each theater's INI (`map::theater::theater_ini_names`: the file
[`theater_suffix`](ini-roots.md) selects, else the stock name such as `snowmd.ini`),
whose tilesets decide each cell's land and height. With a mod in use it is the INI the
theater loader reads, and the agreement also covers the theater tiles the
game folder changes (`map::theater::changed_tiles`, found once per process): by name and
content, each tile file a theater reads whose bytes differ from the ones a retail install
reads, variants included, since map loading picks each cell's variant by how many its tile
has. A theater MIX that takes a retail one's place counts even if it does not open.
The original game (**No mod**) agrees on the theater INIs a retail install ships and
leaves its folder's terrain files, such as a tile pack in `expandmd06.mix`, out of the
agreement. A network match, the random map made for a room and a replay of either read
the original theater INI, tiles and tile palette whatever the game folder holds
(`map::theater::TerrainFiles::Original`), when every tile the map names exists among
them (`loading::init::load_match_theater`), so players whose terrain files differ load
one world. A match whose map names another tile reads the game folder's terrain, and its
start agreement then names those files (`ProcessAssets::match_terrain_digest`): players
whose terrain files differ are refused at that start, each game naming the terrain files
it read, and not before. Skirmish and campaign read the game folder's terrain as before.
A game from before this rule is another version and is refused by the build check first;
a rollback compares the terrain files as that build did.
For a LAN snapshot the host selects the AI file its match
would play. In unmodified Yuri's Revenge with no computer that is the retail
AI file. With a computer or a selected mod the host supplies its game-folder AI.
A new roster is checked again. Skirmish, local campaign and launcher sessions
continue to use their existing AI selection.

With a
mod in use ([modding guide](modding.md#the-mods-folder)) it also covers every file in the mod's
folder but `mod.ini`, `veraui.ini` and `mod-files.txt`, by path and content. For a room snapshot, its shared INIs are compared through that snapshot. Players whose remaining mod files differ are
refused as on any rules difference. A file that only shows, plays or tells one player
something is left out by the ending of its name (`mod_files::SHOWN_KINDS`): text tables
(`.csf`), fonts (`.fnt`), movies (`.bik`, `.vqa`), pictures only screens draw (`.pcx`, `.png`,
`.jpg`, `.jpeg`, `.bmp`, `.gif`, `.ico`, `mouse.sha`) and documents (`.txt`, `.md`, `.pdf`, `.rtf`,
`.htm`, `.html`, `.url`, `.log`). The simulation side reads no file of these kinds, and a
Rules, Art, AI or mode INI or a map that includes one is compared as it was read, so players
of one mod with another translation or other screens play together. A sound, EVA or theme
INI that includes one is no longer compared with it, as those INIs are not without a mod.
Sounds, music and palettes still count: the
sound, EVA and theme lists number what a map's triggers name, a theme counts only while
its WAV is there, and whether a palette loads decides a building's death animation. So
does every archive, which can hold any file whatever it is named for. Nothing new is
exchanged: a game from before this is another build and is refused by the build check
first, and a rollback compares those files again. The effective declarations from `mod.ini` that
select what a match plays and the modes and maps a game offers also take part in this
agreement: the Rules, Art, AI, mode roster and map catalog files
(`IniRoots::agreed_files`), every archive name and the Ares requirement. Its display
metadata does not, and neither do the names of the sound, EVA, theme, campaign, mission
and map-selection files, in `mod.ini` or in config.toml's `[ini]`: they name what a game
plays aloud or shows, and two games that differ only in those names play together. An
archive name stays whatever the archive is for, since it mounts into the search order
and can supply any file. A classic RA2 folder mod's detected rules, art, AI, mode and
archive names use these same agreement fields. A rollback uses the older build's file selection.
These choices are frozen at startup and reused when the asset manager is rebuilt.
For [mods distributed in parts](modding.md#mods-distributed-in-parts), the check
compares the assembled files. ZIPs and extracted folders with the same files
and loading declarations give the same agreement.
No packet fields change: released builds still meet the existing build check, a mixed
room cannot start, and a rollback uses that build's loading rules and agreement.
A mod that adds INI files to every map
([modding guide](modding.md#add-to-every-map), `app::mod_additions`) also adds those files
as the game read them for its matches, once per start, so a player whose file changed
after that is refused rather than playing different maps; older builds are refused by
the build check, and a rollback plays them as an ordinary mod's files. The files are read once, starting when the player
opens Network. The participants must agree on the game build.

### Diagnostic replays

Authored matches record reconstructible JSON replays in `replays/`,
offline skirmishes against computer players included.
A replay is written when its match ends or the game closes, and also when an
internal error (a panic) closes the game; the folder keeps the newest 20.
`vera20k --replay <replay.json> --ra2-dir <retail-directory>` opens read-only
playback with camera controls and Escape to close.
`vera20k --replay-verify <replay.json> --ra2-dir <retail-directory>` reconstructs the
accepted launch and replays the production frame transaction without connecting
to the lobby. Startup version, rules, map bytes, seed and initial state must
match. Playback checks the recorded state hashes.
On desktop, `VERA20K_REPLAY_ACTOR=<stable object ID>` logs the drawn and committed
screen positions of a visible unit body at each frame hand-off, including the
selected sprite frame for SHP infantry and SHP vehicles. For aircraft
these positions include the body offset from the flight locomotor. Playback uses
its ordinary cadence, including pictures between logic ticks. Keep a Multiplayer
Campaign map at its recorded logical path under `campaigns/<series>/`. When names
collide, the loader chooses an installed copy by the recorded digest. For
recordings with a bare map filename, the launcher can use an exact SHA-256
match from the replay directory or its parent. Generated maps, solo campaigns and
restored mid-match segments lack standalone diagnostic startup.
`--replay-verify` uses the recorded room rules when present. Older recordings
use the installation’s rules and still check the recorded simulation hash.

Diagnostic JSON checks the log and startup versions before decoding the body.
Save a new recording after upgrading from an incompatible version. The
standalone native replay format has its own compatibility rules. [Campaign
replay commands](campaign-manifest.md#replay-a-played-stage)

Fresh LAN games also seed the bridge-repair MapGen RNG from the
agreed match seed, instead of retaining each player's earlier random-map or
bridge-repair history; on a generated map this replaces the cursor the map's
generation left. The cursor is part of the world hash the start agreement compares,
so a difference stops the start; the per-frame sync checksum does not include it.

| Responsibility | Authoritative owner |
|---|---|
| Pending and scheduled simulation commands, native event dispatch | `sim::command_queue`, `sim::world::network_commands` |
| Event compression/decompression and persistent caches | `net::event_packet` |
| Packet construction, cumulative counts and peer frame progress | `net::command_exchange` |
| Shared reliable send queue, retransmission and response-time history | `net::reliable` |
| Global application message admission, acknowledgements and retirement | `net::global` |
| UDP sockets, datagram checksums and retained send attempts | `net::udp` |
| Startup agreement, send cadence and command scheduling | `net::live_commands` |
| Local adaptive playout and bounded catch-up presentation | `app::match_runtime::frame_pacer` |
| LAN packet layouts and setup payload framing | `net::lan_messages` |
| Participant membership, admitted endpoints and launch state | `app::match_runtime::session::MatchSession` |
| Multiplayer frame-checksum history (`B04474`) and its comparison gate | `sim::command_queue::FrameChecksumState`, held by `app::match_runtime::sim_host::SimHost` |
| Discovery projection, physical LAN lobby/setup service and the host's options | `app::lan_service` |
| Shared map source, generated staging and verified transfer admission | `map::source`, `app::shell_network_setup::maps` |
| Setup UI, map admission and pending handoff | `app::shell_network_setup` |
| Production frame boundary and post-Logic continuation | `app::match_runtime::sim_tick` and `sim::world` |
| Connection dialogs, votes and participant cleanup | `app::match_runtime::network_match` |

Simulation never reads a socket. The app lends the transport-backed command
boundary to the simulation at the established multiplayer queue phase. A pending
network wait saves the post-Logic continuation; resuming it does not repeat Logic
or input admission. Presentation and local input state do not select the shared
simulation update order.

The service retains admitted setup traffic in the global receive queue during
the asynchronous lobby-to-setup transition. Loading retains the frozen setup,
so that transition guard does not block loading progress. Row bindings and
participant membership remain distinct: replacing a human row sends the native
kick, while its departure removes the admitted participant and endpoint.
In VERA's rooms the host's own kick also keeps that address and name out for five
minutes: their joins get the VERA-only denial reason 9, shown as the join ban.

A LAN host sends its full options and its roster as VS31 setup payloads, split over
the reliable global channel (`net::lan_messages::extended_setup`), in place of gamemd's
options text (`0x005DBB60`) and roster packet. The options are a JSON envelope with
`agreement`, `current_speed`, `game_speed`, `admissions`, and `body`. The body
uses `kind: "stock"` and carries `random_map` and `room`. The stock room holds the
seed, setup options, mode, map and metadata, each player's side, colour, start and team
by name, and every row's AI words. A guest applies the envelope to its admitted
participants and reapplies it for a late Type3 only in the same admission epoch and
revision (`app::lan_service::options`).

The build agreement identifies the envelope revision through the existing
source-derived build identity. Mixed builds are refused at join with reason 8, so a
guest reads options only from its own build. An invalid room update, one that names
another build included, uses `VERA:LanOptionsInvalid` and ends that setup. After a
rollback, two games running the earlier build exchange its earlier layout.

### Build check

Two games play together only on one build: their `shell_network_setup::agreement::version()`,
the package version and `VERA20K_NETWORK_BUILD` joined by `:`, must be equal. build.rs hashes
into `VERA20K_NETWORK_BUILD` the files under `src/` and `services/relay-protocol/src`, the
manifests, `Cargo.lock` and `build.rs`, by path and content with CRLF line endings counted as
LF, and every enabled Cargo feature but the test groups, the browser's thread pool
(`wasm-threads`) and the Android app library's `ui-fonts`, which do not change how the game
plays (`network_build::add_features`): every other build has the fallback fonts whatever its
features, and only the Android map-picture helper, which never plays, goes without
([Android](android.md#hd-map-previews)).

- LAN hosts refuse mismatched builds with reason 8. Guests also compare the
  returned host identity before decoding the room's options.
- Startup compares the build identity, world, rules and simulation inputs
  through `StartupAgreement`.
- External launches: `[Settings] ExpectedVersion` is compared with it, as `--probe`
  reports it ([external launches](spawn.md#probe)).

### Room rules

The LAN envelope carries two independent speed values. `current_speed` applies to
the guest's live OptionsClass (`0x005E4DE1`). `game_speed` supplies the setup trackbar
(`0x005E4E01`) and the speed copied into the match at launch (`0x005E74AA`). The
stock body omits the speed, so neither value acquires a second wire owner.

A network room plays its host's rules (`skirmish_launch::HostRules`): the host's
Terrain Deformation box, [Superweapon Limit](superweapon-limit.md),
[Building Production Queue](phobos-building-queue.md) and
[Fix Original Gameplay Bugs](original-bug-fixes.md). They open as the
host's skirmish Game Options and Options page have them, and the host can change them in
the room's Game Options. The LAN payload carries these in
`body.room.options.host_rules`. Every player's game, the host's too, plays
them in place of its own from the next scenario (`ProcessAssets::use_personal_rules`).

The effective settings enter the shared rules digest. A changed map, asset
set, enabled extension or gameplay option can therefore stop a mismatched
start even if every participant uses the same executable.

The player's [Ares setting](ares.md#the-ares-setting) (`[VERA] Ares=`, or a launch
file's `[Settings] Ares=`) is not a room rule: like the mod, each game reads it at start
and plays its own. The rules digest counts it only where it decides which game opens
(`AresSetting::where_it_decides`, `ProcessAssets::agreed_ares_setting`): On, which makes
every game an Ares game and adds the byte a mounted `ares.mix` adds, unless Auto mounts
`ares.mix` for the game too (a selected mod with one in reach); and Off, which adds its
own words, only when Auto would mount it or the game's own rules (the Rules root, a
mod's LANGRULE) hold an Ares key that Off keeps from turning Ares on. Auto, and a
setting that opens the game Auto opens, adds nothing: a player set to Off plays the
original game with players set to Auto, and one set to On plays a mod that ships
`ares.mix` with them. A player whose setting does decide the game is refused in the
room, and that game's text names the setting (`agreement::own_changes_text`). Off also
keeps a mode's or a map's Ares key from turning Ares on, which no room knows before the
match loads: each game adds whether Ares plays in the match it loaded to the rules its
start certifies (`agreement::start_rules`), so those players are refused at the start,
and the game set to Off names its setting there (`agreement::start_changes_text`). The
other players' games cannot tell why and say only that another game differs. Nothing new
is exchanged. A game from before this is another version and is refused by the build
check first; a rollback compares the setting itself again, and one past the setting
reads none and plays Auto.

The launcher probe and the room compare whether the startup rules enable Kratos.
The named rules part is `settings.kratos: true`. When Kratos is off both the agreement
bytes and the rules parts keep their previous form. The final start also compares
the loaded scenario, which can change the eligible infantry and their art. The client
names Kratos when it is active. A version or rules mismatch prevents the start.

NPatch follows the same rule, with its launch setting as well as its data answer.
The rules parts are `settings.npatch` (any NPatch feature or fix plays) and
`settings.npatch_fixes` (the NPExt fix chains play); `settings.ini.VERA.NPatch`
carries the VERA.INI value a launcher copies. The startup agreement bytes carry
the same two effective answers. A game with no NPatch and Auto adds none and
keeps the previous form. On and Off are compared through what the startup rules
play; a map or mode that changes the answer is compared at the loaded match's
start. A mixed room with a build that has no NPatch setting is refused by the
build check, and a rollback reads its old data-only answer.

Phobos follows the same rule, with its launch setting as well as its data answer.
The rules part is `settings.phobos` (Phobos plays in the startup rules), and
`settings.ini.VERA.Phobos` carries the VERA.INI value a launcher copies. The part
leaves `settings.phobos` out while Phobos is off, as for a game that had no
switch; the agreed INI always names the setting. The startup changes header
names `phobos: true` when the startup rules play it, and a mode or map that turns
it on is named at the loaded match's start like Kratos. The answer itself comes
from the same rules, mode and map every player loads, so one build reaches one
answer without a new start field. A mixed room with a build that has no Phobos
setting is refused by the build check, and a rollback reads its old data-only
answer.

[RA2 mode](ra2-mode.md) also changes the active rules. All participants
must agree on the selected edition before loading a map.

### Watching

The local model workflow requires an active human player. A local replay
can be opened after the match.

### Returning after a match

The model workflow returns the human to Skirmish and requires a new invitation
for each model in the next match. A normal LAN room manages its own membership
independently.

### Multiplayer Campaign rooms

Choose an installed series and stage in the room’s mode and map controls. The
host sets the difficulty and assigns a distinct role to every playing
connection. Clients check the stage’s minimum and effective maximum player
counts, then compile the same House bindings, rule policy and control grants.
The effective maximum also respects the number of roles and the room
capacity. With no roles, the map’s `[Basic] Player` supplies one playing House.
The game numbers playing sources in canonical player-name order. Roles that
share a House keep separate source numbers and grants. A watcher has no role
and does not occupy a House. [Campaign authoring, local checks and setup](campaign-manifest.md)

#### Options and admission

LAN sends `ExtendedOptions { agreement, current_speed, game_speed, admissions, body }`
under the existing room scope, `SessionScope { epoch, revision }`. The guest
checks the build in `agreement` before it decodes the tagged body. The accepted
body replaces the older options for that scope.

| Field | Meaning |
| --- | --- |
| `current_speed` | Value already applied by the host. The guest applies it when accepting the options. |
| `game_speed` | Setup trackbar value. The match takes this value at launch. |
| `admissions` | Existing LAN peer admission identities. |
| `body.kind="stock"` | Stock `room` and optional `random_map` record. |
| `body.kind="campaign"` | Authored `room` and host `seed`. |

The campaign room carries `series`, `stage`, `manifest_sha256`, `map_sha256`,
`effective_map_digest`, `attempt`, `player_limit`, `difficulty`,
`playing_sources` and `carry_over`. A playing row contains `player` and `role`.
Players and watchers reconstruct from installed content. The manifest digest
covers the exact `campaign.ini` bytes, the map digest covers the exact map
file, and the effective map digest covers the parsed map after INI includes.
The launcher compares those proofs before admitting the start.

#### Cutscenes and stage changes

A stage attempt belongs to a specific LAN room revision. `MatchSession::NetworkPhase`
owns the result vote and handoff. The host waits for participating peers
at the shared boundary before advancing the scenario. Campaign rooms use
the LAN workflow separately from model-seat Skirmish.

## Native behavior and deliberate bounds

The following notes record the native scheduling and reliability reference for LAN.

- Event packets use the native layouts and persistent compression caches from
  `64B4D0`, `64B660` and `64BDD0`. The packet boundary rejects a semantic event
  without a supported raw command producer rather than inventing a wire form.
  On LAN every packet, FRAMESYNC probes included, starts with VERA's `VCM\x01`
  and a little-endian u64 command frontier within the native 558 bytes, and a
  receiver refuses one without it (`net::event_packet`). VERA's own records,
  which LAN packets carry, are laid out in
  `sim::command`: 0x30 paid superweapon, 0x31 bunker eject (still decoded so older
  recordings play; no input sends it), 0x32 producer cycle, and 0x33 explicit
  target-House economic order. Record 0x34 carries a client module message with
  a source byte, a length byte and a 96-byte data field. The 0x33 body is a native House slot byte, an
  inner economic opcode byte, and 21 bytes of inner payload with zero padding.
  The event header still authenticates the issuing source. The simulation
  requires FullControl over the target. Ordinary production, placement and
  superweapon records continue to use the source's primary House. The build
  check refuses peers with older codecs before play.
- `649CA0` mirrors the local OutList before broadcasting it. Send failures do not
  undo that mirror; the reached native wait and recovery paths decide what
  happens next. Transport queues retain bytes, not gameplay decisions.
- Private and global connections share the `48C3E0` send/retry owner. Global
  admission and FIFO retirement preserve `53FCB0`, `53FF10` and `5400D0` behavior.
- Ordinary acknowledgements use the primary socket even after an alternate-socket
  receive. The native exception is the separate CDEF router connection, which is
  not implemented here.
- Raw UDP send attempts follow `7B23B0`/`7B3AA0`: hard errors retain the exact FIFO
  head; WouldBlock retires that raw attempt. The reliable owner still controls its
  retry. Portable polling supplies write opportunities in place of Win32 events.
- LAN pre/post-GO timing preserves the distinct host and guest paths, including
  conditional primary-global response-time reads and signed versus unsigned
  arithmetic. Guest GO completion gives the primary global channel its separate
  timing. After gameplay peers are installed, `52EA18`/`52EA4F` select independent
  private and primary-global retry intervals.
- The initial successful player barrier resets response history through the
  shared `48BAA0` owner. This preserves pending traffic, original send timestamps,
  sequence counters and receive history.
- Ordinary waits use the private response maximum from `542450`; primary-global
  acknowledgement history is excluded. The native optional extra channel at
  manager `+50` remains an unimplemented dependency.
- LAN application messages reserve 19 bytes and one terminator for the name.
  A sender within the roster uses the room's agreed identity. An address outside it
  (a rebound address, or a second socket) still shows the packet's own.
  A LAN name is the saved player name's bytes: gamemd copies them into each packet
  (`5DC6A6`) and shows them one byte to a character (`735120`), so every player,
  the sender too, sees the same name, and a name beyond ASCII shows as its bytes.
  The packet is unchanged. Older builds on Windows sent other bytes for such a
  name than they used themselves, so a game they hosted could not be joined;
  different builds meet only in the lobby, where such a name now looks different.
- A player's colour travels as the number the lobby lists it under: 0 to 7 for
  gamemd's eight, 8 for an observer and 9 to 30 for VERA's
  [extra lobby colours](skirmish-colors.md). The LAN fields already carry
  that range. A room reserves one colour per player while enough are available.
- LAN chat in the lobby and setup rooms carries gamemd's fixed chat colour,
  `0x0000F0F0` (`5DE360`), not the player's colour number; match chat carries the
  number, and co-op's score screen the fixed colour. Different builds meet only in
  the lobby, where older ones already sent the fixed colour; they show others'
  lines as `name: text` and their own lobby lines twice. The packet is unchanged.
- Setup Back retains transport history within a lobby visit. A fresh post-match
  visit resets queues, sequence history, observations and lobby timing while
  retaining the portable socket bindings. A returning guest waits for the
  admitted host's discovery ID. Same-named games keep their own advertisements.
- The lobby lists at most 64 advertised games and keeps at most 256 player
  observations, and at most 4 games and 8 observations from one IPv4 address.
  While a list (or an address's share) is full, a new sender is ignored until a
  listed one stops sending and expires; listed rows keep refreshing.

## Local Harness co-command

The local model integration carries two opt-in launch settings, `harness_assist` and `harness_transfer`. Disabled values are omitted. The direct handshake compares the serialized session and map. The launch roster, initial teams and live alliances limit each grant. Models retain their own authenticated sources. Assisted production uses the existing target-House record for the desktop House. Each House keeps its own money and factory slots.

Event `0x36` is a Harness gift. Its nine payload bytes are a little-endian 64-bit stable entity ID followed by the one-byte destination House index. Only the model that owns the object can give it to an eligible teammate. Every peer rechecks permissions and ownership before committing the change. The lobby does not offer these settings in ordinary LAN rooms. The launcher uses the same binary and version-specific working directory for all local peers. Use a matching launcher and MCP process after upgrading or rolling back. A recording with these settings needs a compatible player.

## Local map study, departures and recordings

The local invitation optionally pins static study to the transferred map via `static_sha256`. Pregame map selection, chat and names use a versioned local directory. Repacking sends the standard archive and yard conversion events together. Peers report departures from the committed roster. Local logs can contain an optional post-game chat array, including team chat. Playback ignores it. Chat delivery and chat packets are unchanged.

For a multi-object gift the updated Harness uses event `0x37` for each object. It appends a nonzero little-endian u32 call number to the nine bytes of `0x36`. The recipient's EVA announces the first successful transfer per source and call. Each object still passes its own ownership and permission checks. Single gifts and earlier replays retain `0x36`. Earlier clients cannot decode `0x37`. Use the same local executable for all peers and keep the updated player for recordings containing batch gifts. Switch the launcher, desktop binary and MCP service together on upgrade or rollback.
