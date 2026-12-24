# External launches

A launcher outside the game starts a match with `-SPAWN` and a `spawn.ini`. Before it does,
headless commands answer what that launch needs: the version says which build this is, the probe
says what a launch on this installation is checked against, and the random-map command makes the
file of a random-map room. The probe and the random-map command run in a folder whose
`config.toml` names the game folder; the version needs none. Each opens no window, prints one
JSON line on stdout and exits 0; on failure it exits non-zero with the reason on stderr. The
browser package exports them as functions ([Wasm guide](wasm.md)).

## Version

```sh
vera20k --version
vera20k --probe --version
```

Both print the probe's `version` and `build_identity` (below) and nothing else, without a game
folder, retail files or rules:

```json
{"version":"0.3.9:<network build>","build_identity":{"package_version":"0.3.9","network_build":"<sha-256>","phobos":true,"npatch":true,"verax":true,"target":"macos","commit":"00f524cc8…"}}
```

`package_version` is `Cargo.toml`'s, which a release raises right after it is made, so a
development build names the release it leads to. `commit` is the commit the builder named in
`VERA20K_COMMIT` when building (the Release workflow does), or `null`. Neither `commit` nor
`target` decides who plays together; `version` does.

A build from before this command treats `--version` as an unknown launch argument and starts the
game, while it refuses `--probe --version` with a usage error. A launcher that may meet such a
build asks with `--probe --version` and treats a failure as "this build cannot say". In the
browser, `version()` returns the same JSON text; it needs no imported files, and a package without
it lacks the export.

## Probe

```sh
vera20k --probe [--ra2-dir <dir>] [--map <map-file>] [--mod <folder> | --no-mod] [--ares Auto|On|Off] [--lang <tag>]
```

It reports the multiplayer `version` (`[Settings] ExpectedVersion`) and its parts
(`build_identity`, as [Version](#version) prints it), the default mode's `rules_digest` (`ExpectedRulesDigest`) and every loaded
mode's digest in `game_modes`, the `map` given (`file`, `byte_length`, `digest` for the room's
`map_metadata.digest`, `source_sha256` for `ExpectedMapDigest`, `effective_digest`) and its
`max_start_waypoints`, the `Side=` values (`countries`), the `Color=` values (`colors`), the
`campaigns` a single-player launch may start (each mission's `scenario`, `name` and the `briefing`
text the game shows, empty when it has none), and `"generate_map": true` when the
build has the random-map command below. A build without it
lacks the field and would start the game for `--generate-map`, so check it first.
`max_offline_houses` is the most houses a launch with one human seats,
120, as offline Skirmish does: `AIPlayers` up to 119, AI rows `Multi2` to `Multi120`, starts
(`[SpawnLocations]`) and `[HouseTeams]` numbers 0 to 119. Every other launch seats at most 30
houses, with starts and teams 0 to 29. A build that lacks the field seats 30 in every launch.
`"shared_starts": true` says the build reads [shared starts](#shared-starts); a build without it
lacks the field and refuses a shared start. `"cooperative_shared_starts": true` says it reads them
in Cooperative too; a build without that field refuses one there. `"spectators_alone": true` says it
starts a launch in which every human [watches](#spectators) two or more AI. `"house_bots": true` says it
seats [bot modules](#bot-seats), and `bots` lists the
installation's Bots folder (`file` and `sha256` of each); a build without them lacks both fields
and refuses `[HouseBots]`.
The game folder comes from `config.toml` unless `--ra2-dir` names one, the mod from `config.toml`
unless `--mod` or `--no-mod` chooses, the Ares setting from VERA.INI unless `--ares` names the
one `spawn.ini`'s `[Settings] Ares=` will, the interface language (which translates `countries`'s
labels and `campaigns`'s titles, descriptions and briefings via VERA's language files and mod
`strings.ini` / `strings.<tag>.ini`) from VERA.INI or the system locale unless `--lang` names a
language tag such as `zh-CN` (regional/script tags such as `zh-Hans-CN` or `de-DE` match the closest
installed language, and unknown tags fall back to `en`), and [RA2 Mode](ra2-mode.md) from VERA.INI or `-ra2`, as
the game takes it; `--generate-map` takes RA2 Mode the same way. In the browser, `probe(map_name)` returns the same JSON
text.

The mode catalog is the selected mod's `[Files] Modes`, or `MPModesMD.ini` by default. The
probe's default is loaded mode 1 when its class supports Skirmish, otherwise the first loaded
Skirmish mode. For a launch selecting another `GameMode`, use that row's digest from
`game_modes`. Custom ids are reported too; if the catalog has no mode 1, the launcher must name
its chosen id explicitly in `spawn.ini`.

For a client folder with no usable Skirmish mode, `game_modes` is empty.
The top-level digest then covers the selected base rules with no mode
override. A launcher can still offer the enabled missions in `campaigns`.
For imported campaign lists, each entry is one authored mission, in selector
order, with the author's display text and scenario filename.

### Rules parts

`rules_parts`, beside `rules_digest` and in each `game_modes` row, is that digest in parts, so a
launcher can say what differs when two players' digests do. A build that lacks the field reports
only the digest. The parts never decide a match: games play together when their `rules_digest`s
agree.

```json
{"v":2,"digest":"<16 hex>",
 "files":[{"id":"rules","name":"rulesmd.ini","digest":"<16 hex>","source":"retail","changed":false},
          {"id":"art","name":"artmd.ini","digest":"<16 hex>","source":"loose","changed":true,
           "sections":["General","NUKE"],"sections_more":0}],
 "settings":{"terrain_deformation":false,"superweapon_limit":0,"ares":"auto","ares_mix":false,
             "ini_roots_stock":true,"mod":null,
             "ini":{"VERA":{"Ares":"Auto","FixOriginalBugs":"no","Kratos":"Auto",
                            "NPatch":"Auto","Phobos":"Auto","RA2Mode":"no","SuperweaponLimit":"0",
                            "TerrainDeformation":"no","WasmBudget":"0"}}},
 "mod_check":null}
```

`v` is 2: the agreed INI always names `VERA.Phobos`, including when Phobos is off.
A launcher that reads the fields needs no change; this is a later form, not a new
decision.

- `digest`: the first 16 hex digits of the SHA-256 of the object as compact JSON without `digest`,
  keys in the order shown. The same parts give the same digest on every platform.
- `files`: one part per component of `rules_digest`, in its order: `rules` (the Rules root
  without the Options switches, which `settings` names), `langrule` (only when read), `art`, `ai`,
  `mode` (the mode's INI; none for a mode without one), `theater:<ini name>` for each theater's INI,
  `tiles` (the theater tiles the game folder changes), and with a mod `mod_files` (its folder) and
  `map_additions` (when it has any). Without a mod the theater parts are the copies a retail
  install ships (`source` `retail`, unchanged) and `tiles` is `absent`: the original game leaves
  its folder's terrain files to each match ([Networking](Networking.md)), so they are in no part. `name` is the file name, never a path; `digest` the first 16
  hex digits of the part's digest, or `absent`; `source` `retail` (the original archives), `loose`
  (a file in the game folder), `mix:<archive>` (another archive by its lowercased name, such as `expandmd99.mix`), `mod`
  or `unknown`; `changed` whether it differs from the retail copy in what the part's digest
  reads. The art and theater parts leave out VERA's drawing keys (`Picture=`, `PictureSize=`,
  `CameoPicture=`, `AltCameoPicture=`, `Model=`, `ModelSize=`, `ModelVoxels=` in the Art INI,
  `PictureFileName=` in a theater INI; [picture and model art](picture-model-art.md)) and a
  section they leave empty, as their digests do: an art pack's INI that only adds them is
  `changed: false` and its digest is the retail one's. A changed INI names in
  `sections` the sections that differ from the retail copy (added, removed or changed), sorted, at
  most 20, and counts the rest in `sections_more`, those keys left out alike. A launcher
  that compares `digest`, `changed` and `sections` as before needs no change: a build
  without this reads such an INI as changed (its digest differs too).
  The `ai` part and `rules_digest` name the game folder's AI INI. A network match that seats no
  computer reads the retail copy instead ([Networking](Networking.md)), so two games that differ
  only in `ai` would play such a match together, though their digests differ: a launcher that
  compares `rules_digest` keeps them apart as before.
- `settings`: the Options switches the game plays (`terrain_deformation`, `superweapon_limit`,
  `building_production_queue` and `original_ai`, the last two left out while off and only ever on
  in a single-player game: a network launch plays them off, as the probe reports them, and its
  computers play [VERA AI](vera-ai.md)), the Ares setting as the digest
  counts it (`on` or `off` where the setting decides which game opens; `auto` for Auto and for a
  setting that opens the game Auto opens, such as Off without a mod), whether
  `ares.mix` is mounted, `kratos: true` when the startup rules enable Kratos,
  `npatch: true` when any NPatch feature or fix plays and `npatch_fixes: true`
  when its fix chains play, `phobos: true` when the startup rules play Phobos
  (each omitted while off), whether the INI roots listed under `resources` and the theater suffix are
  all YR's (`ini_roots_stock`), `ra2: true` when [RA2 Mode](ra2-mode.md) is on (left out while
  off), and the mod (`title` and `version`, from its `mod.ini`, else its folder's
  name; `version` is empty without one). When a mod requires Ares or the game reads one of these INI roots
  or archives under another name than YR's, `resources` names them as the digest compares them, lowercased:
  `requires_ares`, `roots` (Rules, Art, AI, mode and map catalog) and `archives` (expansion and
  map prefixes, multiplayer and theme archives, movie prefix); otherwise it is left out. The
  sound, EVA, theme, campaign, mission and map-selection roots are in no part: the digest does
  not compare their names.
  A filename read from a mod’s static patch table contributes the same resource
  name and digest input as the equivalent declaration in `mod.ini`.
  When the host enables automation, the rules parts include
  `settings.automation_allowed: true`. The player-facing label is “Allow automation”.
  While the switch is off, the field is omitted.
  `settings.ini` lists the effective launch settings in VERA.INI form, including defaults.
  The `[VERA]` keys are `Ares`, `Kratos`, `NPatch`, `Phobos`, `RA2Mode`,
  `TerrainDeformation`, `SuperweaponLimit`, `FixOriginalBugs` and `WasmBudget`. With
  [Fix Original Gameplay Bugs](original-bug-fixes.md) on, the settings also carry
  `fix_original_bugs: true`; while it is off, the field is omitted. A launcher can show
  a difference by section and key.
  To apply the host's settings, use the player's own probe to determine which section and key
  pairs may be written. Ignore unknown pairs. Accept only single-line scalar strings in the
  format the game writes for that key, and assign each value through an INI writer. Probe
  again and compare `rules_digest` before starting. On leaving the room, restore the player's
  original file entries and remove keys that were originally absent.
  A new build can expose another key through its own probe. Settings from the game folder
  (`ares_mix`) or config.toml (`ini_roots_stock` and `resources`) are reported separately.
- `mod_check`: with a mod that carries a `mod-files.txt`, where its files part from that list
  (`changed`, `missing`, `extra`, at most 20 paths each); otherwise null. It can name a file the
  `mod_files` part leaves out: one that only shows, plays or tells something, such as a `.csf`
  ([Networking](Networking.md)).

The object is at most 8192 bytes: longer lists are cut first, then free text (file names,
sources, the mod's title and version, the `resources` names) to 64 characters, and last the files from the end; `digest`
is always that of the object as sent.

A `-SPAWN` launch whose `ExpectedRulesDigest` differs fails as before, with the reason, and its
`spawn_result.json` (in the browser, the `spawn:finished:` report) adds
`"failure": "rules_mismatch"` and this game's `rules_parts` for the launched mode. A network match
logs its `Rules parts:` when it starts. When a launcher's match is refused at the start, the
game's box says what this game changes from the original game and that the launcher shows the
details.

## Shared starts

In any mode, Cooperative too, two or more playing humans may write the same explicit
`[SpawnLocations] MultiN` start. They then control one House together, as players who pick the
same start in VERA's own rooms do ([Networking](Networking.md)). The human with the lowest
`SourceIndex` on that start leads it: the House plays the leader's `Side`, `Color` and team, and
the other players' are ignored. The House counts once wherever houses are counted: the map's
starts, the distinct colours of up to eight houses, the two playing participants a multiplayer
launch needs (except in Cooperative, where both partners count), and the teams the mode admits.
In Cooperative the House also stands for the human start the second partner leaves free, so the
mission's units and reinforcements for that player still reach the pair.
Each player keeps their own `SourceIndex` and `ResumePings` entry, so `PlayerCount`
and the 30-participant limit still count every human. In `spawn.ini` an AI never shares a start,
with a human or another AI, and a spectator still has none. Check the probe's `shared_starts`
first, and for Cooperative its `cooperative_shared_starts`.

## Spectators

`[IsSpectator] MultiN=yes` has human `MultiN` watch: it takes no country, colour, start or team,
so its `[SpawnLocations]` entry is left out and it is in no `[MultiN_Alliances]`. A multiplayer
launch admits spectators beside the players, and watching two or more AI play as everyone in a VERA
room may ([Networking](Networking.md)). A single-player launch (`PlayerCount=1`) admits
one too, as Skirmish's Observer does: its one human watches while two or more AI play
(`AIPlayers=2` or more, not all on one team), and the game takes the observer's colour for it.
The match runs until one AI, or one team of them, is left. The spectator sees no verdict, but its
`spawn_result.json` reports its observer House's `lost`, and it names no winner. A build from
before this refuses a single-player spectator, and says so: check the probe's
`spectators_alone` first.

```ini
[Settings]
Name=Watcher
Scenario=spawnmap.ini
PlayerCount=1
AIPlayers=2
[IsSpectator]
Multi1=yes
[HouseHandicaps]
Multi2=0
Multi3=0
[HouseCountries]
Multi2=0
Multi3=8
[HouseColors]
Multi2=0
Multi3=1
```

## Bot seats

A computer player can be played by a bot module instead of the game's own AI
([RFC 0001 section 6j](rfcs/0001-wasm-extension-modules.md#6j-bot-seats)): a `.wasm` file in the
Bots folder of the player's settings folder (beside `Maps` and `Mods`; in the browser, the folder
its page fills with `import_bot_file`, [Wasm](wasm.md#bots)). `[HouseBots] MultiN=` names
the file for computer player `MultiN`, and `[HouseBotDigests] MultiN=` gives the SHA-256 of its
bytes. Each seat needs both. Two seats may name the same file, and each gets its own copy of the
bot. With a spectator, people can watch two bots play each other:

```ini
[Settings]
Name=Watcher
Scenario=spawnmap.ini
PlayerCount=1
AIPlayers=2
[IsSpectator]
Multi1=yes
[HouseHandicaps]
Multi2=1
Multi3=1
[HouseCountries]
Multi2=0
Multi3=8
[HouseColors]
Multi2=0
Multi3=1
[HouseBots]
Multi2=rush.wasm
Multi3=armor.wasm
[HouseBotDigests]
Multi2=92af3623c351a9560fe42c5f5e747d0d1f9df88ca347d6aa1894d36906a6f5f0
Multi3=5bcd353ba5c6d65a8f5d31705c642f820c346e943f69894705144ba68994273d
```

- The file name has no folder: letters, digits, `-`, `_`, `.` and spaces, at most 64 bytes, ending
  in `.wasm`. The probe's `bots` lists the Bots folder with each file's digest.
- When the match loads, the game reads each file from its Bots folder and checks its digest. A
  missing file, a different digest or a module that cannot be a bot fails the launch and says
  which seat and file. `spawn_result.json` reports it as a failed launch.
- A bot seat keeps its `[HouseHandicaps]` difficulty and its country, colour, start and team.
- In a network launch every player's `spawn.ini` names the same bots and digests, and every player
  needs the files in their Bots folder. The game downloads no bot. Games that seat different bots,
  or a build without bot seats, do not start together: the start compares each world's state,
  which includes the bot seats.
- A bot that stops during the match (a trap or its budget run out) leaves its house idle. Every
  player is told the seat, the file and the reason. Its units still defend themselves, but the
  game's AI does not take over.

## Random maps

A random-map room carries no map file. It carries the random map's share code (`VR1-…`, the
Generate Map dialog's [Share Code](random-map-extras.md#tools)) and the SHA-256 of the file the
host made from it. Every player makes the file from the code, checks the digest, and plays the file
as an ordinary map, with that digest as `ExpectedMapDigest`.

```sh
vera20k --generate-map (--code <VR1-…> | --sed <file>) --output <map-file> [--mod <folder> | --no-mod]
```

The input is a share code, in either case, or a `.SED` file whose `[RandomMap]` section holds the
options:

| Key | Values |
| --- | --- |
| `Width`, `Height` | the same value: 0 to 3 for Small to Very Large, 4 to 7 for 160, 250, 350 and 500 cells |
| `NumPlayers` | 2 to 120; a map for more than 30 plays offline |
| `Seed` | 0 to 65535; required |
| `MapType` | 0 archipelago, 1 continent, 2 team continent, 3 inland, 4 mountainous |
| `Theater` | 0 temperate, 1 snow |
| `VeraFair` | `yes` for Fair Starts |
| `Ruggedness`, `WaterAmount`, `Tiberium`, `TiberiumLayout`, `Vegetation`, `Resources`, `Time`, `Accessibility`, `RegionSize` | optional, as the dialog's sliders |

Out-of-range numbers are clamped as the dialog clamps them. Another theater, Urban Presence
(`VeraUrban`) and the [Extras](random-map-extras.md) are refused for now, and so is a map that
cannot place every player. Generation uses the same default mode and its rules as the probe.
If that mode disallows random maps, generation reports the mode id and refuses the request.

It writes the map to `--output`, replacing that file only once the new one is complete: a
multiplayer map named `Random Map <seed>` with its preview and start header. Then it prints

```json
{"code":"VR1-…","sha256":"<64 hex digits>","byte_length":123456,"seed":4242,"players":2}
```

`code` is the options' code as this build writes it, `sha256` the file's digest in lowercase hex,
`seed` the options' seed (Fair Starts may have built the map from a later one), and `players` the
starts the map holds, which is the options' player count.

The file depends only on the options, this build's generator and the game's files, so the same
input makes the same bytes on Windows, macOS, Linux and in the browser. A mod's files would change
it: rooms pass `--no-mod`. VERA.INI's Ares setting and Options switches are not read. Another VERA
version may make another map from the same code, which the digest check then reports.

In the browser, `generate_map(input)` takes the code or the `.SED` text and returns a promise of
`{ report, bytes }`: `report` is the JSON line above and `bytes` the file. It reads the retail files
mounted with `mount_retail`, never a mod, and rejects with an `Error` saying what is wrong. Call it
before a launch or between launches, as `probe`. It runs on the page's thread, which it holds until
the map is made, on the threaded package too: only that thread reads the retail files
([Game files](wasm.md#game-files)).

## Upstream protocol archive

<a id="online-rooms"></a>
<a id="watching"></a>

The current external-launch interface supports local games. The Internet
room and live viewing sections belong to the upstream protocol. For model
seats use [the MCP integration](../../integrations/harness/MCP.zh-CN.md).

[VERA 0.4.9 · `-SPAWN`](https://github.com/YuriPlanet/vera20k/blob/e7aa8bf0230425835d74643e2c38b6cd5cd0acb2/docs/en/spawn.md)
