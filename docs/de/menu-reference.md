---
layout: default
title: "Menüreferenz"
lang: de
---

# Menüreferenz

*Maschinelle Erstübersetzung; Termini, Code und Pfade bleiben unverändert, im Zweifel gilt das englische Original.*

Die Übersicht folgt den lokalen Menüs von VERA 0.4.9. In RA2 AI Online 1.0 können im Gefecht bis zu sieben Modellplätze und die Rechte der Modelle gewählt werden. Das Netzwerkmenü öffnet das LAN-Spiel. Internet-Menü und integrierte Aktualisierung entfallen.

**Anmerkungen**

- Retail-Etiketten (Tasten, die mit `GUI:`, `STT:`, `TXT_` beginnen) stammen vom `ra2md.csf` des Spielers. VERAs eigene Etiketten stammen von `src/i18n/vera20k.en.ini`.
- 【】 gibt an, wo ein Wert gespeichert wird. Ein `[Section] Key` ohne Dateinamen befindet sich in VERA.INI.
- „Nur dieser Lauf“ bedeutet, dass der Wert im Speicher verbleibt und beim Neustart des Spiels zurückgesetzt wird.

## 1. Außerhalb eines Spiels

```
Launch
├─ EA logo / intro movie (only Esc skips them; the intro plays on the first launch only)
├─ Startup splash (at least 6 s, no controls)
├─ Startup failure card (game files not found / menu failed to load / config.toml unreadable / settings folder unusable)
│   ├─ Quit
│   └─ Import Game Files (Android only) → Choose Folder / Cancel / Close
│
└─ Main Menu
    ├─ Single Player
    │   ├─ New Campaign → campaign selection: Allied / Soviet emblem (click to start), Difficulty slider (Easy/Normal/Hard)【[Options] Difficulty】, Back
    │   ├─ Load Saved Game (greyed with no saves): save list (double-click loads), Load, Back
    │   ├─ Skirmish setup
    │   │   ├─ Player name【[MultiPlayer] Handle】
    │   │   ├─ Each row (8 shown, up to 120 slots): Side, Color, Start, Team; computer rows add AI (None/Easy/Normal/Hard)
    │   │   ├─ Sliders: Game Speed (incl. 90 ticks/s and Unlimited), Credits (5000–10000, plus 30000 and 100000), Unit Count
    │   │   ├─ Checkboxes: Short Game, MCV Repacks, Crates Appear, Super Weapons, Build Off Ally
    │   │   │     【all of the above in [Skirmish]; the rows in SkirmishSetups.ini】
    │   │   ├─ Quick Team Setup list: Team Starts, Team Colors, Balance teams, Players vs AI, AIs in 2/3/4 teams, No teams;
    │   │   │     Bulk Seat Actions list: Fill with AI (Easy/Normal/Hard/random), Open closed seats, Remove all AI (VERA)
    │   │   ├─ Map preview (click enlarges)
    │   │   ├─ Start Game / Back
    │   │   ├─ Game Options box: Superweapon Limit (Off, 2–20)【[VERA] SuperweaponLimit】, Tech Level (1–10), Bases, Fog of War,
    │   │   │     Multi-Engineer, Harvester Truce【[Skirmish] TechLevel / Bases / FogOfWar / MultiEngineer / HarvesterTruce】,
    │   │   │     Terrain Deformation【[VERA] TerrainDeformation】, Allow cheat codes【[VERA] SkirmishCheats】, OK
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
    │       │     Multi-Engineer, Harvester Truce; More Options
    │       └─ Superweapon Limit, Destroyable Bridges, In-game Allying, No Yuri, No France, No Spy, No Stolen Tech,
    │             Terrain Deformation, Building Production Queue; Main Options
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

### Optionsfenster (gemeinsam mit dem Hauptmenü und dem Spiel)

| Seite | Einstellungen【Speicher】 |
|---|---|
| **Anzeige** | Zoom【[VERA] Zoom】, Anzeige (Monitor)【[VERA] Display】, Grafik-API【[VERA] GraphicsAPI】*(Nur Windows, nächster Start)*, Farbsehen【[VERA] ColorVisionMode】, Team-Farbstärke 1–10【[VERA] HouseColorStrength】*(in einer Übereinstimmung gesperrt)*, Visuelle Details (Niedrig/Hoch)【[Optionen] DetailLevel】, Vollbild【[VERA] Vollbild】, VSync【[VERA] VSync】*(nicht im Web-Build)*, Hohe Aktualisierungsrate im Kampf【[VERA] HighRefreshRateInBattle】*(nicht im Web-Build)*, Original 4:3-Form【[VERA] OriginalShape】, Leistungsstatistiken *(nicht gespeichert)* |
| **Spieloptionen** | Schwierigkeitsgrad【[Optionen] Schwierigkeit】*(in einem Spiel gesperrt)*, Umschalt-Klick-Stapelwarteschlange【[VERA] ShiftQueue】, Bauproduktionswarteschlange【[VERA] BuildingProductionQueue】*(nächstes Spiel)*, Original-KI【[VERA] OriginalAI】*(nächstes Scharmützel; [VERA-KI](vera-ai.md))*, Automatische Reparatur【[VERA] AutoRepair】, Ares (Auto/Ein/Aus)【[VERA] Ares】*(nächster Start)*, Benutzerdefiniertes Endspiel-Banner / Ergebnis / Film【[VERA] CustomEndGameBanner / Score / Movie】, Commander Clips【[VERA] CommanderFeedback】 |
| **UI-Optionen** | Seitenleistengröße (Normal/Groß/XL)【[VERA] Seitenleiste】, Seitenleistenspalten 2–5【[VERA] Seitenleistenspalten】, HD-Radar【[VERA] HdRadar】, Glatte Seitenleiste【[VERA] SmoothSidebar】, Gesundheitsleisten (Original/Alle Einheiten/Alle Einheiten nicht voll)【[VERA] Gesundheitsleisten】, Tooltips【[Optionen] ToolTips】, Ziellinien【[Optionen] UnitActionLines】, Versteckte Objekte anzeigen【[Options] ShowHidden】, Kompakte Super-Timer【[VERA] CompactSuperTimers】, Gruppierte Super-Timer【[VERA] GroupedSuperTimers】, Detaillierter EVA-Text【[VERA] DetailliertEvaText】, Komforthilfe【[VERA] ConvenienceHelp】; Schaltfläche: Layout bearbeiten *(nur Übereinstimmung)* |
| **Audiooptionen** | Musiklautstärke【[Audio] ScoreVolume】, Tonlautstärke【[Audio] SoundVolume】, Sprachlautstärke【[Audio] VoiceVolume】 |
| **Steuerelemente** | Scrollrate【[Optionen] ScrollRate】, Rechtsklick-Befehle【[VERA] RightClickOrders】, Minimap-Beacons【[VERA] MinimapBeacons】, Mausrad-Zoom【[VERA] MouseWheelZoom】, Cursor am Fenster sperren【[VERA] LockCursor】 |
| **Allgemein** | Sprache【[VERA] Sprache】, Ursprünglicher YR-Stil【[VERA] YROriginalStyle】, HD-Kartenvorschauen【[VERA] HdMapPreviews】*(nicht im Web-Build)*, Einführung überspringen【[VERA] SkipIntro】*(nächster Start)*, Zeichenfolgentasten anzeigen【[VERA] ShowStringKeys】 |

Die hohe Bildwiederholfrequenz im Kampf ist standardmäßig deaktiviert. Schalten Sie es im Display ein oder stellen Sie `HighRefreshRateInBattle=yes` unter `[VERA]` in `VERA.INI` ein. Wenn VSync ein- oder ausgeschaltet ist, kann das Schlachtfeld mit der Bildwiederholfrequenz des Monitors zeichnen, wenn die Zeichnung schnell genug ist. Dadurch kann die Bewegung der Einheit reibungsloser erfolgen und mehr GPU-Zeit beansprucht werden.

Unter Windows wählt die Grafik-API-Liste der Anzeigeseite oder `GraphicsAPI=` unter `[VERA]` in `VERA.INI` den Renderer für den nächsten Start aus: `opengl` startet im OpenGL-Kompatibilitätsmodus und `vulkan` oder `dx12` fragt nur nach dieser API. Wenn die von Ihnen genannte API nicht gestartet werden kann, sagt das Spiel dies in einem Feld und startet in einem anderen, wobei ein Feld übersprungen wird, das bei einem früheren Start fehlgeschlagen ist. Die Standardeinstellung `auto` lässt das Spiel wählen. Wenn ein Vulkan- oder DirectX 12-Start hängt oder das Grafikgerät verliert, versucht der nächste automatische Start die andere API und zeichnet den Fehler in `GraphicsLostAtStart.txt` neben `VERA.INI` auf. Wenn keine API eine Hardware-GPU findet, versucht das Spiel OpenGL. Die Umgebungsvariable `WGPU_BACKEND` hat Vorrang. In der Sprachliste oben steht `[VERA] Language=`, die Sie auch manuell bearbeiten können.

## 2. In einem Spiel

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
│   Alt+A relation colours
└─ Result screens
    ├─ Skirmish / multiplayer score, campaign score: Continue only
    ├─ Co-op campaign results: Continue / Quit, chat
    └─ Campaign defeat: replay? (Yes / No)
```

## Lokale Modellplätze

Im Feld für die Schwierigkeit der Computergegner kann der Host eine Modellnummer wählen. Die Spieloptionen regeln Sicht, Kartenansicht, Befehlsrate, Mithilfe und Übergabe von Einheiten. Der menschliche Host startet die Partie. Siehe [Modellplätze](../../integrations/harness/README.md).

[VERA 0.4.9 · menu-reference.md](https://github.com/YuriPlanet/vera20k/blob/e7aa8bf0230425835d74643e2c38b6cd5cd0acb2/docs/de/menu-reference.md)
