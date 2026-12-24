---
layout: default
title: Menu reference
---

# Menu reference

[简体中文](../zh-CN/menu-reference.md) · **English**

This reference follows the VERA 0.4.9 local menus. In RA2 AI Online 1.0 the host selects up to seven models on the Skirmish page. Each selected slot requires an MCP session. The desktop Network entry opens LAN games. The upstream Internet menu and updater are absent.

**Notes**

- Retail labels (keys starting `GUI:`, `STT:`, `TXT_`) come from the player's `ra2md.csf`. VERA's own labels come from `src/i18n/vera20k.en.ini`.
- 【】 gives where a value is saved. A `[Section] Key` with no file named is in VERA.INI.
- "This run only" means the value lives in memory and resets when the game restarts.

## 1. Outside a match

```
Launch
├─ EA logo / intro movie (only Esc skips them; the intro plays on the first launch only)
├─ Startup splash (at least 6 s, no controls)
├─ Startup failure card (game files not found / menu failed to load / config.toml unreadable / settings folder unusable)
│   ├─ Quit
│   └─ Import Game Files (Android only) → Choose Folder / Choose ZIP / Cancel / Close
│
└─ Main Menu
    ├─ Single Player
    │   ├─ New Campaign → campaign selection: Allied / Soviet emblem (click to start), Difficulty slider (Easy/Normal/Hard)【[Options] Difficulty】, Back
    │   ├─ Load Saved Game (greyed with no saves): save list (double-click loads), Load, Back
    │   ├─ Skirmish setup
    │   │   ├─ Player name【[MultiPlayer] Handle】
    │   │   ├─ Each row (8 shown, up to 120 slots): Side, Color, Start, Team; computer rows add AI (None/Easy/Normal/Hard, then each bot module in the Bots folder (VERA))
    │   │   │     The player's own Side list ends with Observer (VERA): watch two or more computer players play each other
    │   │   ├─ Sliders: Game Speed (incl. 90 ticks/s and Unlimited), Credits (5000–10000, plus 30000 and 100000), Unit Count
    │   │   ├─ Checkboxes: Short Game, MCV Repacks, Crates Appear, Super Weapons, Build Off Ally
    │   │   │     【all of the above in [Skirmish]; the rows in SkirmishSetups.ini】
    │   │   ├─ Quick Team Setup list: Team Starts, Team Colors, Balance teams, Players vs AI, AIs in 2/3/4 teams, No teams;
    │   │   │     Bulk Seat Actions list: Fill with AI (Easy/Normal/Hard/random), Open closed seats, Remove all AI (VERA)
    │   │   ├─ Map preview (click enlarges)
    │   │   ├─ Start Game / Back
    │   │   ├─ Game Options box: Superweapon Limit (Off, 2–20)【[VERA] SuperweaponLimit】, Tech Level (1–10), Bases, Fog of War,
    │   │   │     Multi-Engineer, Harvester Truce【[Skirmish] TechLevel / Bases / FogOfWar / MultiEngineer / HarvesterTruce】,
    │   │   │     No Harvester Auto-Attack【[Skirmish] NoHarvesterAutoAttack】, Terrain Deformation【[VERA] TerrainDeformation】,
    │   │   │     Upgrade Crate Limit (Off, 2–1024)【[Skirmish] UpgradeCrateLimit】, Extra Upgrade Crates【[Skirmish] ExtraUpgradeCrates】,
    │   │   │     Allow cheat codes【[VERA] SkirmishCheats】, Fix Original Gameplay Bugs【[VERA] FixOriginalBugs】, OK
    │   │   └─ Choose Map
    │   │       ├─ Game type list (incl. Favorites), map list, search field, Add/Remove Favorite【MapFavorites.txt】
    │   │       ├─ Use Map / Cancel
    │   │       └─ Create Random Map
    │   │           ├─ Basic: Environment, Time of Day, Theater, Map Size (incl. VERA's Huge to Colossal, 4 sizes), Resources, Players (2–120), Urban Areas (Ares only)
    │   │           ├─ Advanced (2 pages, 13 sliders 0–100): Water, Hills, Buildings, Vegetation, Ore Fields, Plateau Size, Accessibility;
    │   │           │     Tech Buildings, Derelicts, Damage, Civilians, Animals, Neutral Defenders
    │   │           ├─ Extras (3 pages): Share Code, Use a Code, Previous Map, My Preset【Maps/VeraPreset1..5.vpr】;
    │   │           │     Ore Fields, Towns, Base Room, Sea Access, Fair Derricks, Centre Gems, Roads, Mood, War Damage, Countryside, Landmark, Town Fences
    │   │           ├─ Buttons: Surprise Me, Preview Map, Use Map, Save/Load/Delete Map, Export Map (.map),
    │   │           │         Fair Starts On/Off, Presets (1v1 Duel / 30-Player Brawl / City War / Islands / Team Battle / My Preset),
    │   │           │         Basic/Advanced/Extras switch, Cancel
    │   │           └─ Seed browser: list, description, Load/Save/Delete, Back【*.SED in the Maps folder】
    │   └─ Main Menu
    │
    ├─ Network (LAN)
    │   ├─ Lobby: name, Observe checkbox【[MultiPlayer] ObserverMode】, games list (double-click joins), players list, chat, New, Join, Main Menu
    │   ├─ Create Game box: Max players (2–30), Allow spectators (both this run only), OK/Cancel
    │   └─ Game room (see below)
    │
    │   Game room (LAN)
    │   ├─ Right-hand buttons: Start Game (host), Choose Map (host), Game Options, Back
    │   ├─ Each roster row: Player (Open/Closed/AI/Kick/Give Seat/Move to Spectators), Side, Color, Start, Team; host can drag rows between teams; Previous/Next page
    │   ├─ Team bar (host): Teams, Room size, Quick Team Setup list (Team Starts, Team Colors,
    │   │     the quick teams), Bulk Seat Actions list (Fill with AI, Close all, Open closed seats, Remove all AI);
    │   │     each group has a Join/Watch/Join Queue button, and the host also gets Add AI
    │   ├─ Co-op difficulty, chat; with a missing map: Download / Leave
    │   └─ Room Game Options popup, two pages:
    │       ├─ speed, credits, unit count, Tech Level, the five retail checkboxes, Bases, Fog of War,
    │       │     Multi-Engineer, Harvester Truce, No Harvester Auto-Attack; More Options
    │       └─ Superweapon Limit, Destroyable Bridges, In-game Allying, No Yuri, No France, No Spy, No Stolen Tech,
    │             Terrain Deformation, Building Production Queue, Fix Original Gameplay Bugs; Main Options
    │       【retail items in [LAN]; VERA's additions this run only】
    │
    ├─ Movies & Credits: Sneak Peeks, Play Movies → movie list (Play Movie/Back), View Credits, Main Menu
    │
    ├─ Options (6 pages, see the table below)
    │   ├─ Keyboard: category, command list, shortcut capture, Assign, Reset All【[Hotkey]】
    │   ├─ Mods (not in the web build): mod list, Use This Mod【config.toml [paths] mod; restarts】,
    │   │   Open Mods Folder, Check Files, New Mod
    │   └─ Main Menu (saves and returns)
    │
    ├─ Exit Game → confirmation (OK saves then quits / Cancel)
    │
    └─ Front-end Esc menu (VERA's own; Esc on the main menu, Single Player, Skirmish, Choose Map and similar pages)
        Options, Exit Game (quits at once, no confirmation), Cancel, Full Screen, Performance Stats, Language, Set Window Size (desktop only)
```

### Options window (shared by the main menu and the match)

| Page | Settings【storage】 |
|---|---|
| **Display** | Zoom【[VERA] Zoom】, Display (monitor)【[VERA] Display】, Graphics API【[VERA] GraphicsAPI】*(Windows only, next start)*, Color Vision【[VERA] ColorVisionMode】, Team Color Strength 1–10【[VERA] HouseColorStrength】*(locked in a match)*, Visual Details (Low/High)【[Options] DetailLevel】, Full Screen【[VERA] FullScreen】, VSync【[VERA] VSync】*(not in the web build)*, High refresh rate in battle【[VERA] HighRefreshRateInBattle】*(not in the web build)*, Original 4:3 Shape【[VERA] OriginalShape】, Performance Stats *(not saved)* |
| **Game Options** | Difficulty【[Options] Difficulty】*(locked in a match)*, Shift-Click Batch Queue【[VERA] ShiftQueue】, Building Production Queue【[VERA] BuildingProductionQueue】*(next game)*, Original AI【[VERA] OriginalAI】*(next skirmish; [VERA AI](vera-ai.md))*, Auto Repair【[VERA] AutoRepair】, Ares (Auto/On/Off)【[VERA] Ares】*(next launch)*, Custom End Game Banner / Score / Movie【[VERA] CustomEndGameBanner / Score / Movie】, Commander Clips【[VERA] CommanderFeedback】 |
| **UI Options** | Sidebar size (Normal/Large/XL)【[VERA] Sidebar】, Sidebar Columns 2–5【[VERA] SidebarColumns】, HD Radar【[VERA] HdRadar】, Smooth Sidebar【[VERA] SmoothSidebar】, Health Bars (Original/All Units/All Units Not Full)【[VERA] HealthBars】, Tooltips【[Options] ToolTips】, Target Lines【[Options] UnitActionLines】, See Hidden Objects【[Options] ShowHidden】, Compact Super Timers【[VERA] CompactSuperTimers】, Grouped Super Timers【[VERA] GroupedSuperTimers】, Detailed EVA Text【[VERA] DetailedEvaText】, Convenience Help【[VERA] ConvenienceHelp】; button: Edit Layout *(match only)* |
| **Audio Options** | Output Device【[VERA] AudioOutput】*(not in the web build)*, Music Volume【[Audio] ScoreVolume】, Sound Volume【[Audio] SoundVolume】, Voice Volume【[Audio] VoiceVolume】 |
| **Controls** | Scroll Rate【[Options] ScrollRate】, Right-Click Orders【[VERA] RightClickOrders】, Minimap Beacons【[VERA] MinimapBeacons】, Mouse Wheel Zoom【[VERA] MouseWheelZoom】, Touch Controls【[VERA] TouchControls】*(Android only, next battle)*, Lock Cursor to Window【[VERA] LockCursorInMatch】*(during a match; the browser page's `?lock-cursor=on|off`, or `VERA20K_LOCK_CURSOR=on|off` when the game starts, sets it and saves it)* |
| **General** | Language【[VERA] Language】, Original YR Style【[VERA] YROriginalStyle】, Smooth unit movement【[VERA] RenderInterpolation】, HD Map Previews【[VERA] HdMapPreviews】*(not in the web build)*, Skip Intro【[VERA] SkipIntro】*(next launch)*, Show String Keys【[VERA] ShowStringKeys】 |

High refresh rate in battle is off by default. Turn it on in Display or set `HighRefreshRateInBattle=yes` under `[VERA]` in `VERA.INI`. With VSync on or off, the battlefield can draw at the monitor's refresh rate when drawing is fast enough. This can make unit movement smoother and use more GPU time.

Set `GroupCreditsDigits=yes` under `[VERA]` in `VERA.INI` to group the sidebar money counter in threes (for example, `12 345 678`). The setting defaults to `no`.

On Windows, the Display page's Graphics API list, or `GraphicsAPI=` under `[VERA]` in `VERA.INI`, picks the renderer for the next start: `opengl` starts in OpenGL compatibility mode, and `vulkan` or `dx12` asks for that API alone. If the API you name cannot start, the game says so in a box and starts on another, skipping one that failed at an earlier start. The default, `auto`, lets the game choose. If a Vulkan or DirectX 12 startup hangs or loses the graphics device, the next automatic start tries the other API and records the failure in `GraphicsLostAtStart.txt` beside `VERA.INI`. If neither API finds a hardware GPU, the game tries OpenGL. On a Mac whose graphics driver cannot build some of the game's shaders, as on some older Intel graphics, the game draws the way OpenGL compatibility mode does, by itself. The `WGPU_BACKEND` environment variable takes precedence. The Language list above writes `[VERA] Language=`, which you can also edit by hand.

The Audio page's Output Device list picks where the music and sound play. Its first row, `<device> (Default)`, follows the system's default output: change the default in the system's sound settings and the game moves within a second. The rows under it pin one device by its id, saved as `AudioOutput=` under `[VERA]` in `VERA.INI` (blank is the default row). A pinned device that is unplugged stays picked: the game plays on the default until it is back. Sounds playing at a move are cut; the song plays on from where it was.

## 2. In a match

```
In a match
├─ In-game menu (Esc or the sidebar Options tab; pauses the local game while open)
│   ├─ Game Controls page (always shown first)
│   │   Game Speed【[Options] GameSpeed】, Scroll Rate, the three volumes, Target Lines, See Hidden Objects, Tooltips
│   │   Buttons: Set Window Size (desktop only), Keyboard, Sound
│   ├─ Options column: Keyboard + the 6 Options pages above (no Mods) + Back
│   ├─ Sound page: the three volumes, Shuffle / Repeat【[Audio] IsScoreShuffle / IsScoreRepeat】, track list, Play, Stop, Back
│   ├─ Keyboard page (same as the front end)
│   ├─ Load / Save / Delete Game (single player only): save list, save name, confirmation
│   ├─ Abort Mission → Leave / Restart (campaign) or Observe (network) / Resume Mission
│   └─ Resume Mission
├─ Diplomacy (sidebar Diplomacy tab or Tab): Allies and Chat checkboxes per player;
│     Taunts On【[MultiPlayer] LANTaunts】; Return
│   └─ In campaign and co-op the tab opens the Mission Briefing instead (Return only)
├─ Reconnect / kick dialog (opens when a player stalls): propose removing a player, Quit Game
├─ Layout edit (Ctrl+Alt+E or Edit Layout on UI Options): drag interface parts, Save【veraui.ini】/ Reset; Esc cancels
├─ Command bar: Beacon, Planning Mode, hide/show
├─ Hotkeys that change a setting:
│   Ctrl+Alt+F Performance Stats, Alt+Enter Full Screen, Ctrl+Alt+L Lock Cursor, Ctrl+Alt+K Show String Keys,
│   Ctrl+Alt+H Convenience Help,
│   Ctrl+Alt+T superweapon building timers【[VERA] SuperweaponBuildingTimers; no Options control】,
│   Alt+A relation colours, Alt+T team colours
└─ Result screens
    ├─ Skirmish / multiplayer score, campaign score: Continue only
    ├─ Co-op campaign results: Continue / Quit, chat
    └─ Campaign defeat: replay? (Yes / No)
```

## Local model seats

Choose a numbered model in the computer difficulty list and wait for its registration. Skirmish options control visibility, map study, order limits and permissions for co-command and ownership transfer. The human host starts the match. See [the model-seat guide](../../integrations/harness/README.md).

[VERA 0.4.9 · Original menu inventory](https://github.com/YuriPlanet/vera20k/blob/e7aa8bf0230425835d74643e2c38b6cd5cd0acb2/docs/en/menu-reference.md)
