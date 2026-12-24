//! Private metadata for the local MCP bridge. Use the game's final rules
//! (including mode and map), never scan entities or infer an opponent's army.
//! The bridge exposes a rule row only after delivering the type to the player.

use crate::rules::object_type::ObjectCategory;
use crate::sim::runtime::SimRuntime;
use serde_json::{Value, json};

pub(super) fn type_rules(rt: &SimRuntime) -> Value {
    use ObjectCategory::{Aircraft, Building, Infantry, Vehicle};
    let rules = &rt.resources.rules;
    let mut rows = serde_json::Map::new();
    for category in [Infantry, Vehicle, Aircraft, Building] {
        for id in rules.type_array_ids(category) {
            let Some(obj) = rules.object(id) else {
                continue;
            };
            let mut row = json!({
                "category":obj.category, "ui_name":obj.ui_name, "name":obj.name,
                "base_cost":obj.cost, "strength":obj.strength, "armor":obj.armor,
                "sight_cells":obj.sight, "tech_level":obj.tech_level,
            });
            if obj.category == Building {
                row["power"] = json!(obj.power);
                row["size"] = json!(obj.foundation.dimensions());
            } else {
                row["speed"] = json!(obj.speed);
                row["naval"] = json!(obj.naval);
            }
            rows.insert(id.clone(), row);
        }
    }
    Value::Object(rows)
}
