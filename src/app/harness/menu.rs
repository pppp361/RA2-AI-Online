//! Local invitations only. Publish confirmed menu choices, never live map state.
//! The launcher owns SQLite, the page owns the edit and the displayed history.
use crate::app::{
    AppState,
    map_picture::{MapPictureRequest, canvas::WorldRect},
};
use crate::map::source;
use crate::ui::skirmish_shell::SkirmishShellState;
use anyhow::{Context, Result, ensure};
use serde_json::json;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct Menu {
    published: Option<String>,
    next_read: Option<Instant>,
    last_chat: Vec<u8>,
    narrow_chat: bool,
    sequence: u64,
    pub(super) transcripts: Vec<std::path::PathBuf>,
}

fn publish(state: &AppState, root: &Path, name: &str) -> Result<()> {
    let config = state.config.game_config().context("missing game folder")?;
    let assets = state.process_assets.manager().context("no assets")?;
    ensure!(
        !assets.mod_selected() && !crate::map::rmg::is_seed_selection(name),
        "select an existing stock map"
    );
    let source = source::load_network_map_ini(&config.paths.ra2_dir, name, assets)?.source;
    let (len, sha) = source.physical_identity().context("no map file")?;
    let directory = root.join("atlas").join(sha);
    fs::create_dir_all(&directory)?;
    let bytes = source::prepare_transfer_map_source(&source, assets)?.read(sha, len)?;
    fs::write(directory.join("source.tmp"), bytes)?;
    fs::rename(directory.join("source.tmp"), directory.join("source.map"))?;
    let idx = state.frontend.skirmish_shell_state.selected_map_idx();
    let entry = state
        .maps
        .catalog()
        .shell_maps()
        .get(idx)
        .context("no map")?;
    let packet = json!({"sha256":sha,"map":Path::new(name).file_name().and_then(|s| s.to_str()).unwrap_or("map"),
        "title":entry.display_name,"capacity":entry.player_capacity});
    fs::write(root.join("selection.tmp"), serde_json::to_vec(&packet)?)?;
    fs::rename(root.join("selection.tmp"), root.join("selection.json"))?;
    Ok(())
}

pub(crate) fn sync(state: &mut AppState) {
    use crate::app::shell_route::ShellRoute;
    let menu = &mut state.harness_menu;
    let skirmish = state.frontend.chrome.shell_route() == ShellRoute::Skirmish
        && matches!(
            state.frontend.chrome.screen(),
            crate::ui::game_screen::GameScreen::MainMenu
        )
        && state.harness_return.is_none();
    if !skirmish && menu.published.is_none() {
        return;
    }
    let shell = &state.frontend.skirmish_shell_state;
    if !shell.has_harness_controls() && menu.published.is_none() {
        return;
    }
    let selection = (skirmish && shell.harness_static_map() && shell.harness_lobby_map())
        .then(|| {
            state
                .maps
                .catalog()
                .shell_maps()
                .get(shell.selected_map_idx())
        })
        .flatten()
        .map(|map| map.file_name.as_str());
    let changed = menu.published.as_deref() != selection;
    let now = Instant::now();
    if !changed
        && menu.next_read.is_some_and(|deadline| deadline > now)
        && shell.chat.pending.is_empty()
    {
        return;
    }
    menu.next_read = Some(now + Duration::from_millis(200));
    let Some(root) = SkirmishShellState::harness_lobby() else {
        return;
    };
    if changed {
        menu.published = selection.map(str::to_owned);
        // Retire the previous permission before attempting another load.
        let _ = fs::remove_file(root.join("selection.json"));
        if let Some(name) = selection
            && let Err(error) = publish(state, &root, name)
        {
            log::warn!("Map study unavailable: {error:#}");
        }
    }
    if !skirmish {
        return;
    }
    let menu = &mut state.harness_menu;
    let narrow = shell.is_wide() && !shell.panel_map();
    let chat = &mut state.frontend.skirmish_shell_state.chat;
    for (number, body) in std::mem::take(&mut chat.pending) {
        menu.sequence += 1;
        let tmp = root.join("post.tmp");
        let out = root.join(format!("post-{:016}.json", menu.sequence));
        if fs::write(&tmp, json!({"alias":number,"text":body}).to_string())
            .and_then(|_| fs::rename(tmp, out))
            .is_err()
        {
            chat.lines.push(crate::i18n::tr("VERA:ModelChatFailed"));
        }
    }
    let path = root.join("chat.json");
    if fs::metadata(&path).is_ok_and(|m| m.len() <= 131072)
        && let Ok(bytes) = fs::read(path)
        && (bytes != menu.last_chat || narrow != menu.narrow_chat)
        && let Ok(lines) = serde_json::from_slice::<Vec<String>>(&bytes)
    {
        menu.last_chat = bytes;
        menu.narrow_chat = narrow;
        use crate::ui::lan_shell::{LanChatLine, append_wrapped};
        let mut rows = Vec::new();
        for line in lines {
            append_wrapped(
                &mut rows,
                LanChatLine {
                    text: line.encode_utf16().collect(),
                    color: 0,
                },
                if narrow { 204 } else { 526 },
                |units| {
                    state
                        .renderer
                        .bit_font
                        .text_width(&String::from_utf16_lossy(units)) as i32
                },
            );
        }
        chat.lines = rows
            .into_iter()
            .map(|r| String::from_utf16_lossy(&r.text))
            .collect();
        state.platform.window.request_redraw();
    }
}

/// Run only in a separate --map-picture world with no live network, opponent,
/// starting units or advancing clock. Coordinates match tactical.rs and orders.
pub(crate) fn write_terrain(
    state: &crate::app::match_runtime::state::MatchState,
    request: &MapPictureRequest,
    view: WorldRect,
) -> Result<()> {
    use crate::map::entities::EntityCategory;
    use vera20k_core::play_cli::{ground_symbol, resource_symbol};
    let rt = state
        .sim_runtime
        .runtime()
        .context("no map picture world")?;
    let sim = &rt.simulation;
    let terrain = sim.resolved_terrain().context("no terrain")?;
    let (w, h) = (terrain.width(), terrain.height());
    ensure!(
        w > 0 && h > 0 && usize::from(w) * usize::from(h) <= 2048 * 2048,
        "unsupported terrain size"
    );
    let mut rows = Vec::new();
    let mut levels = Vec::new();
    for y in 0..h {
        let mut row = String::new();
        let mut heights = String::new();
        for x in 0..w {
            if let Some(c) = terrain.cell(x, y).filter(|c| !c.outside_playfield) {
                row.push(char::from(
                    resource_symbol(rt, x, y).unwrap_or_else(|| ground_symbol(c)),
                ));
                heights.push(char::from(b'!' + c.level.min(92)));
            } else {
                row.push(' ');
                heights.push(' ');
            }
        }
        rows.push(row);
        levels.push(heights);
    }
    let (sx, sy) = crate::util::lepton::subcell_lepton_offset(None);
    let starts: Vec<_> = sim
        .session()
        .mp_start_waypoints()
        .iter()
        .filter_map(|(&n, &(x, y))| {
            let level = terrain.cell(x, y)?.level;
            let (px, py) = crate::util::lepton::lepton_to_screen(x, y, sx, sy, level);
            Some(json!({"number":n+1,"cell":[x,y],"world":[px as i32-view.x,py as i32-view.y]}))
        })
        .collect();
    let names = sim.interner();
    let mut buildings = Vec::new();
    let mut picture_safe = true;
    for e in sim
        .entities()
        .values_sorted()
        .filter(|e| e.is_alive() && !e.in_limbo())
    {
        if sim
            .houses()
            .get(&e.owner())
            .and_then(|h| h.country())
            .is_some_and(|country| rt.resources.rules.country_multiplay(names.resolve(country)))
        {
            picture_safe = false;
            continue;
        }
        if e.category() == EntityCategory::Structure {
            buildings.push(json!({"type":names.resolve(e.type_ref()),"cell":[e.position.rx(),e.position.ry()]}));
        }
    }
    let data = json!({"sha256":request.sha256(),"size":[w,h],"rows":rows,"levels":levels,
        "starts":starts,"neutral_buildings":buildings,"picture_safe":picture_safe,"world_size":[view.w,view.h]});
    fs::write(
        request.output().with_extension("json"),
        serde_json::to_vec(&data)?,
    )?;
    Ok(())
}

impl Menu {
    pub(crate) fn append_chat(&mut self, log: &mut crate::sim::replay::ReplayLog) {
        use std::io::{BufRead, Read};
        for path in self.transcripts.drain(..) {
            let Ok(file) = fs::File::open(path) else {
                continue;
            };
            for line in std::io::BufReader::new(file.take(16 * 1024 * 1024))
                .lines()
                .map_while(Result::ok)
            {
                if let Ok(entry) = serde_json::from_str::<serde_json::Value>(&line)
                    && entry["tick"].is_u64()
                    && entry["text"].is_string()
                {
                    log.chat.push(entry);
                }
            }
        }
        log.chat
            .sort_by_key(|e| (e["tick"].as_u64(), e["sent_ms"].as_u64()));
    }
}
