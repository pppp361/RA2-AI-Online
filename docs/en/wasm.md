# Browser WebAssembly preview

[English](wasm.md) | [简体中文](../zh-CN/wasm.md)

The browser target in RA2 AI Online 1.0 offers a single-player preview based
on VERA 0.4.9. Use the Windows application for model seats or LAN games.
The original web transport is documented in the [protocol archive](wasm-net.md).

## Build

Requirements: stable Rust, Python 3.11 or newer, and `wasm-bindgen-cli` at the
version recorded for `wasm-bindgen` in `Cargo.lock` (currently 0.2.127).

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.127 --locked
python3 tools/wasm/build.py
```

The helper builds the client library as a `cdylib` with
`--target wasm32-unknown-unknown --no-default-features --features wasm` and
packages its bindings, host page, ice terrain and skirmish map into `target/wasm-dist/`. By default
it uses the `wasm` profile, which players download: optimized for size, fat LTO,
one codegen unit and no symbol names; it takes several times as long to build
(on 2026-11-09 the single-player Wasm was 16.5 MB, 4.6 MB compressed with brotli, against 45.6 MB and 10.3 MB with `fast`). Use `--profile fast` while editing, or `--profile release`. It
checks that the binding CLI matches the lockfile and sets an 8 MiB Wasm stack
for the engine. It also builds `src/bin/snapshot-layout.rs` for the host first:
the browser engine compiles in the saved-game layout id
(`VERA20K_SNAPSHOT_LAYOUT`) instead of tracing its saved types at run time.
Desktop artifact types, default features and build commands are unchanged.

The browser engine embeds none of the interface's bundled fonts. They (Noto Sans,
Noto Sans CJK and 19 script fonts, about 30 MB) and Unifont's CJK glyph table are
copied with their licences to `pkg/fonts/`. The engine starts fetching Noto Sans
and the glyph table, which draw GAME.FNT's missing letters, as soon as it
loads. The host awaits `fonts_ready()` before calling `start_game` or `start_spawn`.
It fetches each other font the first time text needs a character only that font draws, such as a Thai name
in a chat. A host that serves the package must serve that folder too. Each URL
carries its file's version, so a browser keeps the fonts across engine updates.
Every host should also serve `pkg/Terrain/vera_ice.mix` and
`pkg/Terrain/vera_ice_tiles.ini` beside the bindings. The same `fonts_ready()`
promise waits for the engine to fetch them into `/Terrain/` before launch.
Await it before probing a map with `VeraIce=yes` as well. Other maps can start
if these files are missing. The engine does not set a window icon in the browser build.

The equivalent compilation command (without JS packaging) is:

```sh
python3 -m tools.cargo_run -- rustc -p vera20k --lib \
  --target wasm32-unknown-unknown --no-default-features --features wasm \
  --profile fast --locked --crate-type cdylib -- -C link-arg=-zstack-size=8388608
```

## Local preview

```sh
python3 -m http.server 8000 --bind 127.0.0.1 --directory target/wasm-dist
```

Open `http://localhost:8000` in a browser with WebGPU or WebGL2. The page
requires a secure context (HTTPS or localhost). Select an extracted retail
Yuri's Revenge resource folder, then click Start. The single-player host reads these files locally.
Audio is prepared in that click to satisfy browser autoplay
policy. At each start the page copies the chosen files into its origin private
file system and the engine reads them from there as the game asks
([Game files](#game-files)), so an installation needs as much free disk space
and no more memory than the game uses.

The host installs `Maps/Arctic_Circle_16_Ice_Passages.map` into the browser
profile on first use. Serve the `Maps/` folder beside the page. Players' edits
and deletions persist across visits.

The host restores and queues settings/save writes in IndexedDB for this origin.
The page shows storage failures and pending writes. Engine writes complete in
memory before the asynchronous storage transaction completes; wait for the
saved status before closing. Clearing site data removes these copies. Persistence
callbacks report only `/saves/`, which is what `restore_user_file` accepts. The
supplied page also registers the separate `set_replay_callback((name, bytes) => ...)`
and keeps only the latest closed diagnostic replay segment in a separate IndexedDB
database on this origin. Download the latest from **Local diagnostic replays**;
these files are never restored into the engine or uploaded. Normal exit waits
for both queues. A custom host that does not register a replay callback discards
these segments. The copied retail files are replaced at each start. Where the
browser has the File System Access API (Chrome, Edge), the launcher keeps a read
handle to the chosen folder in a separate `vera20k-wasm-launcher` database and
offers one-click Continue on the next visit; other browsers ask for the folder again.

## Multi-threaded build (experimental)

`--threads` runs each tick on a simulation Web Worker beside the draw, and its
parallel work on a Rayon pool of Web Workers. This option requires a pinned
nightly because the standard library needs Wasm atomics. Desktop and
default browser builds stay on stable.

```sh
rustup toolchain install nightly-2026-10-15 --profile minimal --component rust-src --target wasm32-unknown-unknown
python3 tools/wasm/build.py --threads
python3 tools/wasm/serve.py
```

Shared memory requires cross-origin isolation, so the page must be served with
`Cross-Origin-Opener-Policy: same-origin` and
`Cross-Origin-Embedder-Policy: require-corp`. `serve.py` sends both; a plain
`http.server` does not, and the host page then reports the missing headers when the pool fails to start.
Other hosts must send them too and await `initThreadPool(workers)` after
`init()`; without that call the package runs simulation work serially, on the
main thread.

Rendering, audio and input stay on the main thread, which
never waits for another thread, because waiting there traps. A page can also run
ticks on a simulation worker beside the draw, as the desktop simulation thread
does ([The browser](sim-thread.md#the-browser)). It is off by default: call
`set_simulation_thread("1")` before `start_game` or `start_spawn` (the supplied
host takes `?simulation-thread=1`). A frame then goes to the worker when its tick
costs more than publishing the frame; `"always"` lends every frame the worker can
take and `"0"` keeps it off. While a tick
runs, the page draws the last published frame and holds window events until the
tick is back. Frames that tick on the main thread (all of them with the worker
off, or when catching up and replaying earlier frames)
spin while the pool works, running no engine code meanwhile. Results do not
depend on the pool size or on where a tick ran. A panic or trap on the simulation
worker, or a panic on a pool worker during its tick, is reported as
`engine-error` at the next frame; one on a pool worker during a main-thread tick
leaves the main thread spinning, so the tab freezes instead.

## Compatibility boundary

All browser implementations require both the `wasm` Cargo feature and the
`wasm32-unknown-unknown` target. Enabling `wasm` on a desktop target still selects
the desktop implementations. A browser build without `wasm` is rejected.

- `util::time` re-exports the existing standard clocks on desktop and `web-time`
  in the browser; simulation tick and RNG algorithms remain unchanged.
- `util::file_system` re-exports standard file operations on desktop. In the
  browser the retail files are mounted under `/retail` and read on demand
  ([Game files](#game-files)); imported mods live under `/mods/<folder>`, saves under
  `/saves`, and profiles under `/saves/profile`; MIX archives of imported files share
  their bytes instead of memory mapping.
- Browser work runs serially through the existing parallel-work interface.
  Native Rayon and worker-thread paths stay selected on desktop.
- GPU acquisition yields through the existing initialization jobs. Rendering
  uses an offscreen sRGB frame and a canvas presentation pass. Browser texture
  uploads do not block waiting for GPU completion.
- Without a WebGPU adapter the browser build falls back to WebGL2. WebGL2 has
  no storage buffers, compute or reinterpreting texture views,
  so the renderers that use them select render-target equivalents there
  (`render::webgl`, `gpu::webgl_fallback`); every other device keeps its path.
  The desktop's OpenGL compatibility mode asks for the same device, and so
  does a Metal start whose shader compiler refuses storage arrays
  (`gpu::storage_array_refusal`). A native test translates its shaders to
  GLSL ES 3.00, and `VERA20K_TEST_WEBGL_FALLBACK=1` runs the GPU goldens
  through its passes on a native device.
- The browser entry supplies a canvas, status callback and storage callbacks;
  the existing App retains startup and match lifecycle ownership.

The browser preview runs single-player games. It does not expose LAN
discovery, a connection gateway or Internet matchmaking.

The Generate Map dialog, which generates on a thread of its own, and synchronous
GPU capture are unavailable in the browser. A page makes a random
map's file with `generate_map(input)` instead ([random maps](spawn.md#random-maps)):
it runs on the page's thread, on the threaded package too, as only that thread
reads the retail files ([Game files](#game-files)).
Shifted punctuation shortcuts on non-US keyboard layouts
are not fully mapped. Chat edits take input-method text through a hidden textarea
that the engine adds to the page while one is active (`src/web/ime.rs`), so a host
page needs no markup for it. Large atlas work and synchronous save preparation can
still hold the browser event loop; runtime/performance validation is outstanding.

## Checks

```sh
python3 -m unittest tools.tests.test_cargo_run
python3 -m tools.cargo_run -- test -p vera20k-util --lib --features wasm util::file_system::tests
python3 -m tools.cargo_run -- test -p vera20k-assets --lib --features wasm assets::mix_archive::external::tests
python3 -m tools.cargo_run -- test -p vera20k-rules --lib --features wasm rules::voxel_asset_catalog::lazy_model::tests
python3 -m tools.cargo_run -- test -p vera20k-core --lib --features wasm sim::parallel_web_tests
python3 -m tools.cargo_run -- check -p vera20k --lib --bins
python3 -m tools.cargo_run -- check -p vera20k --lib --bins --features wasm
node --test tools/wasm/tests/*.test.cjs
python3 -m unittest tools.tests.test_wasm_build
```

The memory-filesystem tests check nested resources, shared archive bytes, missing
files, directory creation, exclusive save creation and restored modification
times, and mounted files read in ranges; the MIX tests check that an
archive in a mounted file reads only its index when it opens and each entry once,
as the same archive in memory reads; the declared-model tests check that binding
admits a model from a skeleton with the full model's parts and bounds, and that
its first draw decodes the file once and draws nothing when its bytes changed; the
reader's own test (`tools/wasm/tests/retail_reader.test.cjs`) runs its worker
protocol in a Node worker thread. The serial-work test compares ordered results against native execution.
Check rendered output, audio, persisted reload and save/load in a browser.

## Lifecycle callbacks

Register `set_lifecycle_callback(callback)` after `init()` and before
`start_game` or `start_spawn`. The callback receives a JavaScript object:

```js
set_lifecycle_callback(event => {
    if (event.type === 'match-ended') {
        showMatchResult(event.match);
    } else if (event.type === 'engine-exited') {
        // Flush the host's pending persistence writes before navigating.
        showExitPage(event.reason, event.error);
    } else if (event.type === 'engine-error') {
        showFatalError(event.error);
    }
});
```

- `match-ended`: one event for each installed match that ends through the
  scenario exit paths (win/loss, abort, disconnect or engine shutdown).
  `match` contains `result`, `exit_code`, `mode`, `match_id`, `source_index`,
  `frames`, `duration_seconds`, `opponents_left` and nullable `reason`, using
  the existing external-launch result vocabulary. It also includes `map`
  (the consumed map source), nullable `map_name` (the map's `[Basic] Name`;
  retail multiplayer maps usually have none), `local_house` (the local
  house's simulation name), decimal-string `seed`,
  and nullable `scores`. Score rows contain `house`, `country`, `survived`,
  `kills`, `losses`, `built`, `raw_score` and `score`; they read the simulation's
  finalized snapshot without new RNG draws. `scores: null` means no terminal
  score snapshot was produced, including abort and cooperative paths.
  Ordinary menu launches keep their normal score/menu flow. A campaign
  restart ends the match as `quit`; loading a saved game from inside a match
  replaces it without a `match-ended`.
- `engine-exited`: one terminal event after application teardown, with
  `reason: "quit" | "match-ended" | "error"` and nullable error text. Missing
  asset errors retain their error message when the player presses Quit.
  Startup failure before a match starts emits no fictional `match-ended`.
- `engine-error`: a best-effort panic notification with error text. It does
  not promise orderly teardown. Browser termination or a Wasm trap that never
  reaches the panic hook cannot guarantee a callback.
- `graphics-lost`: the browser lost the canvas's WebGL context and the engine
  could not build its graphics again on a new device: the context stayed away
  10 seconds, was lost a fourth time on the page, or the rebuild failed (a
  loss while a match loads or a movie plays, or a wgpu error on the rebuilt
  graphics). `error` holds the reason. The match keeps running undrawn, still
  until the host reloads the page. A
  loss the engine recovers from (`App::recover_graphics`) sends nothing.

A `start_spawn` launch skips the result-screen Continue button and campaign
continuation. It freezes its result, performs local
cleanup, delivers `match-ended`, and immediately requests engine shutdown;
`engine-exited` follows. The old `spawn:finished:<json>` status notification is
retained once for existing result consumers. A launch refused for its `ExpectedRulesDigest` adds
`"failure": "rules_mismatch"` and the game's `rules_parts` to that report
([rules parts](spawn.md#rules-parts)).

Once `engine-exited` has returned, the same page may call `start_spawn` again:
import the next launch's files with `import_spawn_file`, call `prepare_audio` and
pass a new canvas. The mounted retail files stay; `mount_retail` may mount others
between launches. `restore_user_file`, `version`, `probe` and
`generate_map` work between launches, and each launch rereads the settings. The output
`AudioContext` also stays, so a later launch needs no new user gesture. A launch's
files under `/spawn` are removed when it exits. `can_start_spawn()` says whether
another launch can start. It stays false while a game runs, after `start_game`
and after a panic, which all need a new page/instance. Linear memory never
shrinks, so a host may also want a new page once `memory.buffer.byteLength`
nears the 4 GiB limit.

### Game files

The engine never fetches retail assets and does not hold them in memory: the page
keeps them in its origin private file system (OPFS) and the engine reads them as
the game asks, as the desktop reads its memory-mapped archives.

- `mount_retail(files)` takes an array of `[name, handle]` pairs, `name` a
  relative resource path (`"ra2md.mix"`, `"Taunts/TAUAM05.WAV"`) and `handle` the
  file's OPFS `FileSystemFileHandle`, and returns a Promise. It resolves once every
  file is open and its size known. It rejects with an `Error` whose message starts
  with `in_use:` when another page holds a file open (OPFS sync access handles are
  exclusive: the game is open in another tab), otherwise with the browser's error.
  A second call, before a start or after the engine exited, closes the files of
  the one before first; while a game runs it is refused, and a start waits for no
  mount (it is refused until the Promise settles). A file the player picked from
  their own disk is not in OPFS: copy it there first, as the supplied page does.
- The engine's snippet (`src/web/retail_reader.js`) starts one dedicated Worker
  from an inline source (a Blob URL, so a page whose Content-Security-Policy limits
  workers must allow `blob:` in `worker-src`) and hands it the handles; the worker
  opens a sync access handle per file and serves each read through two
  SharedArrayBuffers, so the page must be cross-origin isolated. The page's thread,
  which may not wait, spins until the bytes are there (a 1 MiB read takes under a
  millisecond); a read without an answer in 5 s fails as an I/O error. The files
  close at `pagehide`, for another page to open; a page restored from the
  back-forward cache reads no more of them and needs a reload.
- A MIX archive in a mounted file reads its header and index when it opens and each
  entry the first time the game asks for it, then keeps it for the archive's life;
  an archive nested in it is read where it lies the same way. A share of an entry
  not yet kept (a theme song, a movie) is read for that player alone and freed
  after it. A loose file (an INI, a taunt) is read whole when asked for. The game
  reads the same bytes as the desktop engine when computing rule digests and file
  hashes. A failed read is logged once and the entry reads as missing.
- Only the page's thread reads these files: on the threaded package a pool or
  simulation worker cannot, which is why `generate_map` runs on the page's thread.

### Mods and imports in parts

The browser build plays a mod as the desktop does (`app::mods`, docs/en/modding.md):
its files read as if copied on top of the game folder. The page has no Mods folder
of the player's own, so it brings the mod a launch plays:

- `import_mod_file(folder, name, bytes)` puts one file of a mod at
  `/mods/<folder>/<name>`. Between launches, as `import_spawn_file`.
- `set_mod(folder)` chooses the mod the next `start_spawn`, `start_game` or
  `probe` plays (`null` for none). It is config.toml's `[paths] mod` on the
  desktop, so a missing folder or a `Needs=` above this version starts the
  original game and says why. `probe` then reports the mod's rules digest and
  campaigns.
- `remove_mod(folder)` drops a mod's files from engine memory before another is
  imported. Linear memory does not shrink, but the next import reuses it.
- A page plays one mod in one game and another, or none, in the next. Each start
  sets the mod's map folder anew (`map::source::set_mod_dir`). The desktop's
  start record (`mod-start.txt`) is not kept: a start that dies ends the page.

A launch or mod file can also arrive in parts, so a large one need not be held whole in the
page as well as in the engine: `import_begin(kind, name, length)` sets the bytes
aside in engine memory, with `kind` `"spawn"` or `"mod:<folder>"`
under the same rules as the two import calls; `import_part(bytes)` fills them in
order and returns `true` once the last part has stored the file. A page can yield
between parts, so its own progress display keeps drawing.

### Bots

The browser's Bots folder ([bot seats](spawn.md#bot-seats), RFC 0001 6j) is `/bots` in engine
memory. The page has no folder of the player's own, so it imports the bots it keeps:

- `import_bot_file(name, bytes)` puts a bot at `/bots/<name>`. `name` is a name a launch may give
  a bot (letters, digits, `-`, `_`, `.`, spaces, at most 64 bytes, ending in `.wasm`), and a bot
  holds at most 8 MiB. Between launches, as `import_spawn_file`.
- `remove_bot_file(name)` drops it, and returns whether the folder held it.
- `probe` lists the folder in `bots` (each file's `file` and `sha256`), the Skirmish page offers
  its bots, and a launch's `[HouseBots]` reads them from it. Nothing reaches the page's storage:
  after a reload, the page imports its bots again.

Calling Start from a lifecycle callback is rejected. Callback exceptions do
not prevent shutdown; returned Promises are not awaited by Rust.

After `engine-exited`, an engine that had started also sends the status
`Exited`. The supplied host uses that status: it hides the game, waits for
pending IndexedDB writes and then tries to close the tab, keeping a warning
visible if storage failed. Reloading closes the mounted retail files. Browser audio
pumping pauses on engine exit; stopping winit alone would leave WebAudio alive.
Desktop startup, scores, process exit codes and result-file writes are unchanged.

## Touch HUD (experiment)

A page can draw its own touch interface over the canvas on a phone or tablet,
in place of the sidebar and the command bar. The engine offers four calls:

- `set_touch_hud(on)` before `start_spawn`/`start_game`: the match plays with
  only the radar, floating at the top left, over a full-screen battlefield and
  without the command bar. A lone finger's drag draws the select box; two
  fingers pan the camera, as does the overlay's stick (`pan`).
- `touch_hud_state()`: what the overlay shows, a JSON string refreshed about
  every 150 ms; empty while the HUD is off. Every object has `v` (1) and
  `inGame`. In a match it also has `credits`, `power` (`out`, `drain`, `low`),
  `observer`, `tabs` (four `{active, disabled}`: Building, Defense, Infantry,
  Vehicle), `items` (every buildable entry of all four strips: `tab`, `id`,
  `name`, `cost`, `progress` 0 to 1, `ready`, `hold`, `building`, `queued`,
  `enabled`), `supers` (`section`, `name`, `ready`,
  `progress`, `online`, `armed`), `selection` (`id`, `name`,
  `count` per type), `groups` (the sizes of teams 1 to 5),
  `attackMove`, `forceFire`, `orderLock` (`attackMove`, `forceFire` or null),
  `aim` (`building` or `super` while one is aimed, else null), `building`
  (`id`, `name`, `factory`: the one selected own building), `info` (`id`,
  `type`, `name`, `hp`, `max`, `mine`, `building`, `cost`: what a long press
  showed, while it lives), `alert` (where the newest base or harvester attack
  the radar still shows is, as `[x, y]` fractions of the canvas, off it when
  below 0 or above 1), `repair`, `sell`, and `radar` (the radar's map
  picture as `[x, y, w, h]` fractions of the canvas). Each `selection` entry
  also has `hp` (its average health, 0 to 1), `building` and `deploy`.
  `menu` is true while the in-game menu is open: the overlay steps aside, and
  touches play as plain taps on it.
- `touch_hud_picture(id)`: a cameo for a production card or a superweapon
  (`items[].id`, `supers[].section`), as `{width, height, data}` with RGBA
  bytes; `null` while the engine draws it (ask again on a later frame),
  `undefined` when there is none.
- `touch_hud_command(json)`: one press. `c` names it: `tab` (`tab` 0 to 3),
  `cameo` (`id`, optional `right` for hold/cancel),
  `super` (`section`), `order` (`order`: `attackMove`, `forceFire`, `guard`,
  `deploy`, `scatter`, `stop`, `follow` or `formation`; `attackMove` and `forceFire` take `lock` to
  stay armed after each order until pressed again), `confirm` and `cancelAim`
  (place or fire what is aimed, or stop aiming), `closeInfo`, `selectAllType`
  (`id`), `selectObject` (`id`), `building` (`action`: `repair`, `sell` or
  `primary`, on the one selected own building), `combat` (optional `kind`:
  `infantry`, `vehicle` or `aircraft`), `group` (`n`,
  optional `assign`),
  `selectType` (`id`), `deselect`, `base`, `event`,
  `menu`, `chat` (`text`: a whole line, sent as the chat edit and
  Enter send it), `repair`, `sell` and `pan`
  (`dx`, `dy`: move the camera by that many CSS pixels of the screen, sent
  each frame a stick is held). Each goes through the input the sidebar, the
  command bar or its key uses.

With the HUD on, a finger on the battlefield plays it this way: a tap clicks,
two taps on an own unit type select every one of them on the screen, a drag
draws the select box, two fingers pan and pinch, and a long press shows what is under it (`info`) or, on empty
ground, starts the select box. While a building or a superweapon is aimed
(`aim`), the aim starts at the middle of the screen, a tap only moves it and
`confirm` places or fires. Without the HUD none of this applies.

A page checks that the calls exist and that `v` is one it knows before
it shows its overlay.
