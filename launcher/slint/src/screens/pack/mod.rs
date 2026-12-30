//! The home screen of a shell pack (spike 0.14, feature `shell-packs`).
//! Builds the active pack's component in `PackHost` (ui/pack-host/on), keeps
//! the pack's `ShellApi` filled and acts on the API's focus ids:
//! "tile-<row>-<col>" opens a tile, "row-<row>" moves to its first tile,
//! "open-settings" opens Settings, "open-network" the network screen.
//! `packs::runtime` draws the core's ring over the pack and watches it.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use launcher_core::weather::UiWeather;
use slint::{ComponentFactory, ComponentHandle};
use slint_interpreter::{ComponentInstance, Value};

use super::{Ctx, Screen};
use crate::data::{Row, Tile, TileAction, TileColors, TileIcon, rows_model};
use crate::packs::{self, bridge, manifest, runtime};
use crate::skin::Look;
use crate::{AppWindow, PackHostData};

pub const SETTINGS: &str = "open-settings";
pub const NETWORK: &str = "open-network";

pub fn make() -> Box<dyn Screen> {
    Box::new(PackScreen::default())
}

/// The pack's component while it is on screen, and what the core last told it.
#[derive(Default)]
struct Host {
    mounted: Option<(ComponentInstance, bridge::Bridge)>,
    /// ShellApi's values, kept so a newly built component gets them too.
    shell: BTreeMap<&'static str, Value>,
}

impl Host {
    fn set(&mut self, property: &'static str, value: Value) {
        if let Some((pack, _)) = &self.mounted
            && let Some(Err(e)) =
                runtime::guarded("the shell API", || pack.set_global_property("ShellApi", property, value.clone()))
        {
            println!("shell pack: ShellApi.{property} could not be set ({e})");
        }
        self.shell.insert(property, value);
    }

    /// A new component: connect it, then give it the settings and ShellApi.
    fn mount(&mut self, ui: &AppWindow, pack: ComponentInstance) {
        let bridge = bridge::connect(ui, &pack);
        if let Some(active) = packs::active() {
            for (id, value) in &active.settings {
                if let Err(e) = pack.set_global_property(manifest::SETTINGS_GLOBAL, id, value.clone()) {
                    println!("shell pack: setting {id} could not be set ({e})");
                }
            }
        }
        for (property, value) in &self.shell {
            let _ = pack.set_global_property("ShellApi", property, value.clone());
        }
        self.mounted = Some((pack, bridge));
    }
}

#[derive(Default)]
struct PackScreen {
    host: Rc<RefCell<Host>>,
    rows: Vec<Row>,
    factory_set: bool,
}

fn is_settings_tile(t: &Tile) -> bool {
    t.action == TileAction::Screen("settings".into())
}

/// The rows as a home screen shows them (ShellApi.rows): the Settings tile
/// and empty rows left out, never empty.
fn shown_rows(rows: &[Row]) -> Vec<Row> {
    let shown: Vec<Row> = rows
        .iter()
        .map(|r| Row { tiles: r.tiles.iter().filter(|t| !is_settings_tile(t)).cloned().collect(), ..r.clone() })
        .filter(|r| !r.tiles.is_empty())
        .collect();
    if !shown.is_empty() {
        return shown;
    }
    vec![Row {
        id: "pack-empty".into(),
        title: "Your apps".into(),
        tiles: vec![Tile {
            id: "pack-add-app".into(),
            name: "Add an app".into(),
            icon: TileIcon::Symbol("add".into()),
            colors: TileColors::Plain,
            action: TileAction::Screen("addApp".into()),
            running: false,
        }],
        most_used: false,
    }]
}

fn credit(weather: &UiWeather) -> String {
    let checked = chrono::DateTime::parse_from_rfc3339(&weather.fetched_at)
        .ok()
        .map(|t| t.with_timezone(&chrono::Local).format("%-I:%M %p").to_string());
    match checked {
        Some(at) if weather.stale => format!("Last checked at {at}. {}", weather.attribution),
        _ => weather.attribution.clone(),
    }
}

/// A focus id of the API: (row, column) of "tile-r-c", (row, -1) of "row-r".
pub fn position(item: &str) -> Option<(i32, i32)> {
    if let Some(rest) = item.strip_prefix("tile-") {
        let (r, c) = rest.split_once('-')?;
        return Some((r.parse().ok()?, c.parse().ok()?));
    }
    Some((item.strip_prefix("row-")?.parse().ok()?, -1))
}

impl PackScreen {
    fn ensure_factory(&mut self, ui: &AppWindow) {
        if self.factory_set {
            return;
        }
        let Some(active) = packs::active() else { return };
        let host = self.host.clone();
        let weak = ui.as_weak();
        let definition = active.definition.clone();
        let factory = ComponentFactory::new(move |ctx| {
            let built = runtime::guarded("building the look", || definition.create_embedded(ctx))?;
            let pack = match built {
                Ok(pack) => pack,
                Err(e) => {
                    runtime::failed(&format!("the look could not be built ({e})"));
                    return None;
                }
            };
            // `create_embedded` has installed the component's bindings and run
            // its `init`: values set now are not overwritten.
            if let Some(ui) = weak.upgrade()
                && let Ok(mut host) = host.try_borrow_mut()
            {
                runtime::guarded("connecting the look", || host.mount(&ui, pack.clone_strong()))?;
            }
            // Its items exist now: the ring finds the focused one at the next frame.
            runtime::value_changed();
            Some(pack)
        });
        ui.global::<PackHostData>().set_factory(factory);
        self.factory_set = true;
    }

    fn show(&mut self, ctx: &mut Ctx) {
        self.rows = shown_rows(&ctx.shared.home_rows());
        let mut host = self.host.borrow_mut();
        host.set("rows", bridge::rows(&rows_model(ctx.ui, &self.rows)));
        if let Some(w) = &ctx.shared.weather {
            host.set("weather-credit", Value::String(credit(w).into()));
            host.set("weather-label", Value::String(format!("Weather in {}", w.place).into()));
        }
    }
}

impl Screen for PackScreen {
    fn enter(&mut self, ctx: &mut Ctx, _view: &str) {
        runtime::attach(ctx.ui);
        self.ensure_factory(ctx.ui);
        self.show(ctx);
        {
            let mut host = self.host.borrow_mut();
            host.set("last-row", Value::Number(0.0));
            host.set("last-col", Value::Number(0.0));
        }
        runtime::changed();
    }

    fn data_changed(&mut self, ctx: &mut Ctx) {
        self.show(ctx);
        runtime::changed();
    }

    fn skin_changed(&mut self, ctx: &mut Ctx, _look: &Look) {
        // Rows carry tile colours that depend on the skin (plain tiles).
        self.show(ctx);
        runtime::changed();
    }

    fn focus_changed(&mut self, _ctx: &mut Ctx, item: &str) {
        {
            let mut host = self.host.borrow_mut();
            host.set("focused", Value::String(item.into()));
            let (row, col) = position(item).unwrap_or((-1, -1));
            host.set("focused-row", Value::Number(f64::from(row)));
            host.set("focused-col", Value::Number(f64::from(col)));
            if col >= 0 {
                host.set("last-row", Value::Number(f64::from(row)));
                host.set("last-col", Value::Number(f64::from(col)));
            }
        }
        runtime::focus_changed(item);
    }

    fn select(&mut self, ctx: &mut Ctx, item: &str) {
        match item {
            SETTINGS => return ctx.open("settings", ""),
            NETWORK => return ctx.open("network", ""),
            _ => {}
        }
        match position(item) {
            Some((r, -1)) => ctx.focus_item(&format!("tile-{r}-0")),
            Some((r, c)) => {
                let tile = usize::try_from(r)
                    .ok()
                    .zip(usize::try_from(c).ok())
                    .and_then(|(r, c)| self.rows.get(r)?.tiles.get(c))
                    .cloned();
                if let Some(tile) = tile {
                    ctx.open_tile(&tile);
                }
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_ids_carry_row_and_column() {
        assert_eq!(position("tile-1-2"), Some((1, 2)));
        assert_eq!(position("row-3"), Some((3, -1)));
        assert_eq!(position(SETTINGS), None);
        assert_eq!(position("tile-x-2"), None);
    }

    #[test]
    fn settings_leaves_the_rows_and_an_empty_home_offers_add_an_app() {
        let rows = shown_rows(&crate::data::sample_rows());
        assert!(rows.iter().flat_map(|r| &r.tiles).all(|t| !is_settings_tile(t)));
        let empty = shown_rows(&[]);
        assert_eq!(empty[0].tiles[0].id, "pack-add-app");
    }
}
