//! Read-only live map queries. Each reply comes from one committed tick.
//! Coordinates are map cells, just like orders. A blank is outside the diamond.

use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

use super::{LivePlayer, PlayerView, SimRuntime};
use crate::map::entities::EntityCategory;
use crate::play_cli::Event;
use crate::rules::object_type::ObjectCategory;
use crate::rules::terrain_rules::LandType;
use crate::sim::game_entity::GameEntity;
use crate::sim::production::ready_building_entity_for_owner;

type Point = [u16; 2];

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Query {
    MapOverview {
        resolution: Option<u16>,
        limit: Option<usize>,
    },
    MapView {
        center: Point,
        radius: Option<u16>,
        resolution: Option<u16>,
        layers: Option<Vec<Layer>>,
        limit: Option<usize>,
    },
    MapSearch {
        target: Target,
        center: Option<Point>,
        radius: Option<u16>,
        limit: Option<usize>,
        filters: Option<ObjectFilters>,
    },
    FindPlacement {
        type_name: String,
        center: Point,
        radius: Option<u16>,
        limit: Option<usize>,
        sort: Option<Sort>,
        grid: Option<bool>,
    },
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Layer {
    Terrain,
    Resources,
    Buildings,
    Units,
    Visibility,
    Height,
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Target {
    Objects,
    Resources,
    Ore,
    Gems,
    NeutralBuildings,
    Bridges,
    Water,
    Coast,
    Enemies,
    EnemyBuildings,
    DamagedUnits,
    Frontier,
    OpenGround,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Sort {
    Distance,
    Scan,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ObjectSort {
    #[default]
    Distance,
    Health,
    HealthDesc,
}

// MCP resolves human colour and seat labels to a house name. Object visibility,
// live alliances, HP and the final hit count all belong to this committed tick.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct ObjectFilters {
    owner: Option<String>,
    relation: Option<String>,
    category: Option<EntityCategory>,
    types: Option<Vec<String>>,
    min_health: Option<u32>,
    max_health: Option<u32>,
    min_health_pct: Option<u8>,
    max_health_pct: Option<u8>,
    inner_radius: u16,
    sort: ObjectSort,
    offset: usize,
}

impl ObjectFilters {
    fn validate(&self, radius: u16) -> Result<(), String> {
        if self.inner_radius > radius
            || self.offset > 1_000_000
            || self
                .relation
                .as_deref()
                .is_some_and(|s| !matches!(s, "own" | "enemy" | "ally" | "neutral"))
            || self.types.as_ref().is_some_and(|types| {
                types.is_empty() || types.len() > 32 || types.iter().any(|s| s.trim().is_empty())
            })
            || self.min_health.unwrap_or(0) > self.max_health.unwrap_or(u32::MAX)
            || self.min_health_pct.unwrap_or(0) > self.max_health_pct.unwrap_or(100)
            || self.max_health_pct.is_some_and(|v| v > 100)
        {
            return Err("invalid object filter range or selector".into());
        }
        Ok(())
    }

    fn matches(&self, rt: &SimRuntime, obj: &GameEntity, side: &str) -> bool {
        let names = rt.simulation.interner();
        let code = names.resolve(obj.type_ref());
        let hp = obj.health.current().max(0) as u32;
        if self.relation.as_deref().is_some_and(|r| r != side)
            || self
                .owner
                .as_deref()
                .is_some_and(|owner| owner != names.resolve(obj.owner()))
            || self.category.is_some_and(|cat| cat != obj.category())
            || self
                .types
                .as_ref()
                .is_some_and(|types| !types.iter().any(|t| t.eq_ignore_ascii_case(code)))
            || hp < self.min_health.unwrap_or(0)
            || hp > self.max_health.unwrap_or(u32::MAX)
        {
            return false;
        }
        if self.min_health_pct.is_none() && self.max_health_pct.is_none() {
            return true;
        }
        let Some(strength) = rt
            .resources
            .rules
            .object(code)
            .map(|t| t.strength)
            .filter(|&v| v > 0)
        else {
            return false;
        };
        let scaled = i64::from(hp) * 100;
        self.min_health_pct
            .is_none_or(|v| scaled >= i64::from(v) * i64::from(strength))
            && self
                .max_health_pct
                .is_none_or(|v| scaled <= i64::from(v) * i64::from(strength))
    }
}

fn distance2([x, y]: Point, [cx, cy]: Point) -> u64 {
    u64::from(x.abs_diff(cx)).pow(2) + u64::from(y.abs_diff(cy)).pow(2)
}

fn distance(d: u64) -> f64 {
    ((d as f64).sqrt() * 10.0).round() / 10.0
}

fn checked<T: Ord>(n: T, low: T, high: T) -> Result<T, String> {
    if n < low || n > high {
        Err("map query out of range".into())
    } else {
        Ok(n)
    }
}

#[derive(Clone, Copy)]
struct Area {
    start: Point,
    end: Point, // exclusive
}

impl Area {
    fn around([x, y]: Point, radius: u16, [w, h]: Point) -> Result<Self, String> {
        if x >= w || y >= h {
            return Err("center outside map bounds".into());
        }
        Ok(Self {
            start: [x.saturating_sub(radius), y.saturating_sub(radius)],
            end: [
                x.saturating_add(radius).saturating_add(1).min(w),
                y.saturating_add(radius).saturating_add(1).min(h),
            ],
        })
    }

    fn contains(&self, [x, y]: Point) -> bool {
        (self.start[0]..self.end[0]).contains(&x) && (self.start[1]..self.end[1]).contains(&y)
    }

    fn points(self) -> impl Iterator<Item = Point> {
        (self.start[1]..self.end[1])
            .flat_map(move |y| (self.start[0]..self.end[0]).map(move |x| [x, y]))
    }

    fn columns(self, step: u16) -> usize {
        (self.end[0] - self.start[0]).div_ceil(step) as usize
    }
    fn length(self, step: u16) -> usize {
        self.columns(step) * (self.end[1] - self.start[1]).div_ceil(step) as usize
    }
    fn index(self, [x, y]: Point, step: u16) -> usize {
        ((y - self.start[1]) / step) as usize * self.columns(step)
            + ((x - self.start[0]) / step) as usize
    }
}

fn rows(cells: &[u8], width: usize) -> Vec<&str> {
    cells
        .chunks(width)
        .map(|r| std::str::from_utf8(r).unwrap_or_default())
        .collect()
}

#[derive(Clone, Copy)]
struct Tile {
    ground: u8,
    resource: Option<u8>,
    sight: u8,
    level: u8,
}

struct Map {
    area: Area,
    tiles: Vec<Tile>,
}

fn neighbours([x, y]: Point) -> impl Iterator<Item = Point> {
    [(-1, 0), (1, 0), (0, -1), (0, 1)]
        .into_iter()
        .filter_map(move |(dx, dy)| Some([x.checked_add_signed(dx)?, y.checked_add_signed(dy)?]))
}

/// Both tactical reads and the isolated pregame render use this legend.
/// Visibility and the choice of world stay the responsibility of the caller.
pub fn ground_symbol(cell: &crate::map::resolved_terrain::ResolvedTerrainCell) -> u8 {
    let land = cell.land_type;
    if cell.has_bridge_deck || cell.bridge_walkable || cell.bridge_transition {
        b'='
    } else if land == LandType::Water.as_index() {
        b'~'
    } else if cell.ground_walk_blocked
        || cell.terrain_object_blocks
        || land == LandType::Rock.as_index()
        || land == LandType::Wall.as_index()
    {
        b'#'
    } else if land == LandType::Road.as_index() {
        b':'
    } else {
        b'.'
    }
}

pub fn resource_symbol(rt: &SimRuntime, x: u16, y: u16) -> Option<u8> {
    let rules = &rt.resources.rules;
    let sim = &rt.simulation;
    sim.overlay_grid().and_then(|grid| {
        let id = grid.cell(x, y).overlay_id?;
        rules
            .overlay_registry()
            .tiberium_type_for_overlay(&rules.tiberium_types, id)
            .ok()
            .flatten()
            .map(|ty| if ty.0 == 1 { b'g' } else { b'o' })
    })
}

impl Map {
    fn read(view: &PlayerView<'_>, area: Area) -> Result<Self, String> {
        let sim = &view.runtime.simulation;
        let terrain = sim.resolved_terrain().ok_or("map unavailable")?;
        let fog = sim.effective_fog_of_war(Some(view.house));
        let blank = Tile {
            ground: b' ',
            resource: None,
            sight: b' ',
            level: 0,
        };
        let mut tiles = Vec::with_capacity(area.length(1));
        for [x, y] in area.points() {
            let Some(cell) = terrain.cell(x, y).filter(|c| !c.outside_playfield) else {
                tiles.push(blank);
                continue;
            };
            let (visible, known) = view.sight(x, y);
            if !known && !visible {
                tiles.push(Tile {
                    ground: b'?',
                    sight: b'?',
                    ..blank
                });
                continue;
            }
            let current = visible || (!fog && known);
            let ground = ground_symbol(cell);
            let resource = current
                .then(|| resource_symbol(view.runtime, x, y))
                .flatten();
            tiles.push(Tile {
                ground,
                resource,
                sight: if current { b'v' } else { b'r' },
                level: cell.level,
            });
        }
        Ok(Self { area, tiles })
    }

    fn tile(&self, p: Point) -> Tile {
        self.tiles[self.area.index(p, 1)]
    }

    // Flood fill each connected patch. The returned point is a real cell in the
    // patch, not its centroid (which might be a rock or outside sight).
    fn clusters(&self, center: Point, radius: u16, target: Target) -> Vec<(u64, Value)> {
        let mut marks: Vec<u8> = self
            .area
            .points()
            .map(|p| {
                if distance2(p, center) > u64::from(radius).pow(2) {
                    return 0;
                }
                let t = self.tile(p);
                match target {
                    Target::Resources => t.resource.unwrap_or(0),
                    Target::Ore if t.resource == Some(b'o') => b'o',
                    Target::Gems if t.resource == Some(b'g') => b'g',
                    Target::Bridges if t.ground == b'=' => b'=',
                    _ => 0,
                }
            })
            .collect();
        let mut out = Vec::new();
        let mut stack = Vec::new();
        for p in self.area.points() {
            let kind = std::mem::take(&mut marks[self.area.index(p, 1)]);
            if kind == 0 {
                continue;
            }
            stack.push(p);
            let mut nearest = (distance2(p, center), p);
            let mut count = 0;
            while let Some(q) = stack.pop() {
                count += 1;
                nearest = nearest.min((distance2(q, center), q));
                for n in neighbours(q).filter(|&n| self.area.contains(n)) {
                    let m = &mut marks[self.area.index(n, 1)];
                    if *m == kind {
                        *m = 0;
                        stack.push(n);
                    }
                }
            }
            let (d, [x, y]) = nearest;
            let kind = match kind {
                b'g' => "gems",
                b'o' => "ore",
                _ => "bridge",
            };
            out.push((
                d,
                json!({"x":x,"y":y,"kind":kind,"cells":count,"distance":distance(d)}),
            ));
        }
        out.sort_by_key(|(d, _)| *d);
        out
    }
}

pub(super) fn side_for(
    rt: &SimRuntime,
    house: crate::sim::intern::InternedId,
    owner: crate::sim::intern::InternedId,
) -> &'static str {
    let sim = &rt.simulation;
    let names = sim.interner();
    if owner == house {
        return "own";
    }
    if sim.house_alliances().is_allied(names, house, owner) {
        return "ally";
    }
    if sim
        .houses()
        .get(&owner)
        .and_then(|state| state.country())
        .is_some_and(|country| rt.resources.rules.country_multiplay(names.resolve(country)))
    {
        "enemy"
    } else {
        "neutral"
    }
}

fn point(o: &GameEntity) -> Point {
    [o.position.rx(), o.position.ry()]
}
fn structure(o: &GameEntity) -> bool {
    o.category() == EntityCategory::Structure
}
fn describe(player: &mut LivePlayer, rt: &SimRuntime, o: &GameEntity, side: &str) -> Value {
    // Only allocate names and aliases for returned rows. A cropped query must
    // not revoke ids for the rest of the map.
    let mut row = player.view(rt).object(o);
    row.id = player.ids.alias(row.id);
    let mut v = json!(row);
    v["relation"] = json!(side);
    if let Some(obj) = rt.resources.rules.object(&row.type_name) {
        v["max_health"] = json!(obj.strength);
        if structure(o) {
            v["size"] = json!(obj.foundation.dimensions());
        }
    }
    v
}

fn first(hits: Vec<(u64, Value)>, limit: usize) -> Vec<Value> {
    hits.into_iter().take(limit).map(|(_, v)| v).collect()
}

const PRIORITY: &[u8] = b" ?.:~#=ogNAFBE";
fn paint(cell: &mut u8, mark: u8) {
    let rank = |c| PRIORITY.iter().position(|&v| v == c);
    if rank(mark) > rank(*cell) {
        *cell = mark;
    }
}

impl LivePlayer {
    pub(super) fn map_query(&mut self, rt: &SimRuntime, query: Query) -> Result<Value, String> {
        let terrain = rt.simulation.resolved_terrain().ok_or("map unavailable")?;
        let size = [terrain.width(), terrain.height()];
        if size.contains(&0) {
            return Err("empty map".into());
        }
        let mut reply =
            json!({"tick":rt.simulation.session().tick(),"map_size":size,"full_map":self.full_map});
        if let Query::FindPlacement {
            type_name,
            center,
            radius,
            limit,
            sort,
            grid,
        } = query
        {
            let limit = checked(limit.unwrap_or(10), 1, 64)?;
            let area = Area::around(center, checked(radius.unwrap_or(10), 0, 16)?, size)?;
            let obj = rt
                .resources
                .rules
                .object(&type_name)
                .filter(|o| o.category == ObjectCategory::Building)
                .ok_or("unknown building type")?;
            reply["event"] = json!("find_placement");
            reply["type_name"] = json!(type_name);
            reply["size"] = json!(obj.foundation.dimensions());
            let ready = rt
                .simulation
                .interner()
                .get(&obj.id)
                .and_then(|ty| {
                    ready_building_entity_for_owner(
                        &rt.simulation,
                        &rt.resources.rules,
                        self.house,
                        ty,
                    )
                })
                .is_some();
            reply["ready"] = json!(ready);
            if !ready {
                reply["valid_count"] = json!(0);
                reply["positions"] = json!([]);
                reply["reason"] = json!("not_ready");
                return Ok(reply);
            }
            let view = self.view(rt);
            let mut cells = vec![b' '; area.length(1)];
            let mut positions = Vec::new();
            for p @ [x, y] in area.points() {
                if terrain.cell(x, y).is_none_or(|c| c.outside_playfield) {
                    continue;
                }
                cells[area.index(p, 1)] = match view.placement(&type_name, x, y) {
                    Ok(Event::Placement { valid: true, .. }) => {
                        positions.push((distance2(p, center), p));
                        b'+'
                    }
                    Ok(_) => b'.',
                    Err(_) => b'?',
                };
            }
            if !matches!(sort, Some(Sort::Scan)) {
                positions.sort_unstable();
            }
            reply["valid_count"] = json!(positions.len());
            reply["positions"] = json!(
                positions
                    .into_iter()
                    .take(limit)
                    .map(|(d, [x, y])| json!({"x":x,"y":y,"distance":distance(d)}))
                    .collect::<Vec<_>>()
            );
            if grid.unwrap_or(false) {
                reply["origin"] = json!(area.start);
                reply["rows"] = json!(rows(&cells, area.columns(1)));
                reply["legend"] = json!("+ valid, . invalid, ? preview unavailable, space outside");
            }
            return Ok(reply);
        }

        let house = self.house;
        let sim = &rt.simulation;
        let home = || {
            let own = || {
                sim.entities()
                    .values_sorted()
                    .filter(|e| e.owner() == house && e.is_alive() && !e.in_limbo())
            };
            own()
                .find(|e| structure(e))
                .or_else(|| own().next())
                .map(point)
                .unwrap_or([size[0] / 2, size[1] / 2])
        };
        let (area, center, step, limit, layers, overview) = match query {
            Query::MapOverview { resolution, limit } => {
                let min_step = size[0].max(size[1]).div_ceil(64);
                let step = checked(
                    resolution.unwrap_or(size[0].max(size[1]).div_ceil(28)),
                    1,
                    64,
                )?;
                (
                    Area {
                        start: [0, 0],
                        end: size,
                    },
                    home(),
                    step.max(min_step),
                    limit.unwrap_or(8),
                    None,
                    true,
                )
            }
            Query::MapView {
                center,
                radius,
                resolution,
                layers,
                limit,
            } => {
                let area = Area::around(center, checked(radius.unwrap_or(10), 0, 32)?, size)?;
                (
                    area,
                    center,
                    checked(resolution.unwrap_or(1), 1, 64)?,
                    limit.unwrap_or(32),
                    layers,
                    false,
                )
            }
            Query::MapSearch {
                target,
                center,
                radius,
                limit,
                filters,
            } => {
                let center = center.unwrap_or_else(home);
                let radius = checked(radius.unwrap_or(40), 0, 1024)?;
                let limit = checked(limit.unwrap_or(8), 1, 64)?;
                let area = Area::around(center, radius, size)?;
                let max_d = u64::from(radius).pow(2);
                let objects = matches!(
                    target,
                    Target::Objects
                        | Target::Enemies
                        | Target::EnemyBuildings
                        | Target::DamagedUnits
                        | Target::NeutralBuildings
                );
                if filters.is_some() && !objects {
                    return Err("object filters require an object search target".into());
                }
                let filters = filters.unwrap_or_default();
                filters.validate(radius)?;
                let min_d = u64::from(filters.inner_radius).pow(2);
                let mut hits = Vec::new();
                match target {
                    Target::Objects
                    | Target::Enemies
                    | Target::EnemyBuildings
                    | Target::DamagedUnits
                    | Target::NeutralBuildings => {
                        let view = self.view(rt);
                        for o in sim.entities().values_sorted() {
                            let d = distance2(point(o), center);
                            if d < min_d || d > max_d || !view.observable(o) {
                                continue;
                            }
                            let side = side_for(rt, house, o.owner());
                            let ok = match target {
                                Target::Objects => true,
                                Target::Enemies => side == "enemy",
                                Target::EnemyBuildings => side == "enemy" && structure(o),
                                Target::NeutralBuildings => side == "neutral" && structure(o),
                                Target::DamagedUnits => {
                                    side == "own"
                                        && rt
                                            .resources
                                            .rules
                                            .object(sim.interner().resolve(o.type_ref()))
                                            .is_some_and(|obj| o.health.current() < obj.strength)
                                }
                                _ => false,
                            };
                            if ok && filters.matches(rt, o, side) {
                                hits.push((d, (o, side)));
                            }
                        }
                        hits.sort_by_key(|(d, (o, _))| {
                            let health = i64::from(o.health.current());
                            let key = match filters.sort {
                                ObjectSort::Distance => 0,
                                ObjectSort::Health => health,
                                ObjectSort::HealthDesc => -health,
                            };
                            (key, *d)
                        });
                        reply["count"] = json!(hits.len());
                        reply["results"] = json!(
                            hits.into_iter()
                                .skip(filters.offset)
                                .take(limit)
                                .map(|(d, (o, side))| {
                                    let mut v = describe(self, rt, o, side);
                                    v["distance"] = json!(distance(d));
                                    v
                                })
                                .collect::<Vec<_>>()
                        );
                    }
                    Target::Resources | Target::Ore | Target::Gems | Target::Bridges => {
                        let map = Map::read(&self.view(rt), area)?;
                        let clusters = map.clusters(center, radius, target);
                        reply["count"] = json!(clusters.len());
                        reply["results"] = json!(first(clusters, limit));
                    }
                    _ => {
                        let map =
                            Map::read(&self.view(rt), Area::around(center, radius + 1, size)?)?;
                        let mut cells = Vec::new();
                        for p in area.points() {
                            let d = distance2(p, center);
                            if d > max_d {
                                continue;
                            }
                            let t = map.tile(p);
                            let adjacent = |ground| {
                                neighbours(p)
                                    .any(|q| map.area.contains(q) && map.tile(q).ground == ground)
                            };
                            let land = matches!(t.ground, b'.' | b':');
                            let ok = match target {
                                Target::Water => t.ground == b'~',
                                Target::Coast => land && adjacent(b'~'),
                                Target::Frontier => land && adjacent(b'?'),
                                Target::OpenGround => {
                                    land && t.resource.is_none() && t.sight == b'v'
                                }
                                _ => false,
                            };
                            if ok {
                                cells.push((d, p));
                            }
                        }
                        reply["count"] = json!(cells.len());
                        if cells.len() > limit {
                            cells.select_nth_unstable(limit);
                            cells.truncate(limit);
                        }
                        cells.sort_unstable();
                        reply["results"]=json!(cells.into_iter().take(limit).map(|(d,p)|{
                            json!({"x":p[0],"y":p[1],"level":map.tile(p).level,"distance":distance(d)})
                        }).collect::<Vec<_>>());
                    }
                }
                reply["event"] = json!("map_search");
                reply["center"] = json!(center);
                let returned = reply["results"].as_array().map_or(0, Vec::len);
                let next = filters.offset.saturating_add(returned);
                let more = reply["count"].as_u64().is_some_and(|n| n > next as u64);
                reply["returned"] = json!(returned);
                reply["truncated"] = json!(more);
                if more && objects {
                    reply["next_offset"] = json!(next);
                }
                return Ok(reply);
            }
            Query::FindPlacement { .. } => return Err("invalid query".into()),
        };
        let limit = checked(limit, 1, 64)?;
        if layers.as_ref().is_some_and(|l| l.is_empty() || l.len() > 6) {
            return Err("invalid layers".into());
        }
        let include = |l| {
            layers
                .as_ref()
                .map_or(l != Layer::Height, |ls| ls.contains(&l))
        };
        let map = Map::read(&self.view(rt), area)?;
        let mut cells = vec![b' '; area.length(step)];
        let mut visibility = cells.clone();
        let mut levels = vec![None; cells.len()];
        let mut known = 0;
        let mut total = 0;
        let mut visible = 0;
        for (p, t) in area.points().zip(&map.tiles) {
            if t.sight == b' ' {
                continue;
            }
            total += 1;
            let i = area.index(p, step);
            if t.sight == b'?' {
                if cells[i] == b' ' {
                    cells[i] = b'?';
                }
                if visibility[i] == b' ' {
                    visibility[i] = b'?';
                }
                continue;
            }
            known += 1;
            if t.sight == b'v' {
                visible += 1;
            }
            visibility[i] = visibility[i].max(t.sight);
            levels[i] = levels[i].max(Some(t.level));
            paint(
                &mut cells[i],
                if include(Layer::Terrain) {
                    t.ground
                } else {
                    b'.'
                },
            );
            if include(Layer::Resources)
                && let Some(r) = t.resource
            {
                paint(&mut cells[i], r);
            }
        }
        let mut selected = Vec::new();
        let mut enemies: BTreeMap<(u16, u16), Vec<&GameEntity>> = BTreeMap::new();
        let view = self.view(rt);
        for o in sim.entities().values_sorted() {
            let p = point(o);
            if !area.contains(p)
                || !include(if structure(o) {
                    Layer::Buildings
                } else {
                    Layer::Units
                })
                || !view.observable(o)
            {
                continue;
            }
            let side = side_for(rt, house, o.owner());
            let mark = match side {
                "own" if structure(o) => b'B',
                "own" => b'F',
                "ally" => b'A',
                "enemy" => b'E',
                _ => b'N',
            };
            paint(&mut cells[area.index(p, step)], mark);
            if overview && side == "enemy" {
                enemies
                    .entry((p[0] / step, p[1] / step))
                    .or_default()
                    .push(o);
            }
            if !overview {
                selected.push((distance2(p, center), o, side));
            }
        }
        let width = area.columns(step);
        reply["origin"] = json!(area.start);
        reply["end_exclusive"] = json!(area.end);
        reply["resolution"] = json!(step);
        reply["rows"] = json!(rows(&cells, width));
        reply["legend"] = json!(
            "space outside, ? unknown, . land, # blocked, ~ water, = bridge, : road, o ore, g gems, B own building, F own unit, A ally, E enemy, N neutral, ! allied beacon"
        );
        reply["exploration"] = json!({"known":known,"visible":visible,"total":total});
        if overview {
            reply["event"] = json!("map_overview");
            let home = center;
            reply["home"] = json!(home);
            for (key, target) in [
                ("resources", Target::Resources),
                ("bridges", Target::Bridges),
            ] {
                let clusters = map.clusters(home, u16::MAX, target);
                reply[format!("{key}_count")] = json!(clusters.len());
                reply[key] = json!(first(clusters, limit));
            }
            let mut groups: Vec<_> = enemies.into_values().collect();
            groups.sort_by_key(|g| g.iter().map(|o| distance2(point(o), home)).min());
            reply["enemy_group_count"] = json!(groups.len());
            reply["enemy_groups"] = json!(
                groups
                    .into_iter()
                    .take(limit)
                    .map(|g| {
                        let mut types = BTreeMap::new();
                        for o in &g {
                            *types
                                .entry(sim.interner().resolve(o.type_ref()))
                                .or_insert(0usize) += 1;
                        }
                        let [x, y] = point(g[0]);
                        json!({"x":x,"y":y,"count":g.len(),"types":types})
                    })
                    .collect::<Vec<_>>()
            );
        } else {
            reply["event"] = json!("map_view");
            if include(Layer::Visibility) {
                reply["visibility"] = json!(rows(&visibility, width));
                reply["sight_legend"] = json!("v visible, r explored, ? unknown, space outside");
            }
            if include(Layer::Height) {
                reply["levels"] = json!(levels.chunks(width).collect::<Vec<_>>());
            }
            selected.sort_by_key(|(d, o, _)| (*d, o.stable_id()));
            reply["object_count"] = json!(selected.len());
            reply["objects"] = json!(
                selected
                    .into_iter()
                    .take(limit)
                    .map(|(_, o, side)| describe(self, rt, o, side))
                    .collect::<Vec<_>>()
            );
        }
        Ok(reply)
    }
}
