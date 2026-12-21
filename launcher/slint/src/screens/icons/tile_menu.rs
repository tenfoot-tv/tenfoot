//! The tile menu: rename, remove, move and order, said once the daemon has saved.

use super::*;

impl Icons {
    pub(super) fn open_tile(&mut self, ctx: &mut Ctx, id: &str) {
        self.tile_id = Some(id.to_string());
        self.show_row(ctx);
        self.described = None;
        self.show_tiles(ctx);
        state(ctx).set_custom(false);
        self.keep_open = None;
        self.show_keep_open(ctx);
        self.closing = None;
        self.logo_query.clear();
        self.online_query.clear();
        self.found.clear();
        self.online_state = find::OnlineState::Idle;
        let count = self.logo_count();
        state(ctx).set_logo_count(count.into());
        state(ctx).set_bundled_count(format!("{} pictures", BUNDLED.len()).into());
        state(ctx).set_tile_colour("Automatic".into());
        self.show_online_choice(ctx);
        self.go(ctx, View::Menu);
        if self.show_still_open(ctx) {
            ctx.focus_item(CLOSE);
        }
        self.ask(ctx, IconsRequest::Describe { app_id: id.to_string() });
    }

    // ----- Kept open in the background -----

    pub(super) fn show_keep_open(&self, ctx: &Ctx) {
        let s = state(ctx);
        s.set_can_keep_open(self.keep_open.is_some());
        s.set_keep_open(self.keep_open == Some(true));
    }

    /// Whether the tile's app waits in the background: the menu offers Close.
    pub(super) fn show_still_open(&self, ctx: &Ctx) -> bool {
        let open = self.tile_id.as_deref().is_some_and(|id| ctx.shared.background.contains(id));
        state(ctx).set_still_open(open);
        open
    }

    /// One press: on to off and back, saved by the daemon.
    pub(super) fn toggle_keep_open(&mut self, ctx: &mut Ctx) {
        let (Some(was), Some(app_id)) = (self.keep_open, self.tile_id.clone()) else { return };
        let on = !was;
        self.keep_open = Some(on);
        self.mock.keep_open(&app_id, on);
        self.show_keep_open(ctx);
        let name = self.tile_name(ctx);
        let said = if on {
            format!("{name} stays open when you go Home.")
        } else {
            format!("{name} closes when you go Home.")
        };
        let pending = Pending { answer: ConfigFile::Apps, ..Pending::rows(said) };
        self.send_pending(ctx, UiMessage::SetAppKeepOpen { app_id, on }, pending);
    }

    /// Back to the menu from the close question, the focus on Close while
    /// the app is still open.
    pub(super) fn keep_app_open(&mut self, ctx: &mut Ctx) {
        self.go(ctx, View::Menu);
        if self.show_still_open(ctx) {
            ctx.focus_item(CLOSE);
        }
    }

    pub(super) fn close_app(&mut self, ctx: &mut Ctx, app_id: String) {
        self.set_status(ctx, &format!("Closing {}…", self.tile_name(ctx)), false);
        self.closing = Some(app_id.clone());
        ctx.send(UiMessage::CloseApp { app_id });
    }

    /// The daemon's `running`: Close goes with the app, and the focus with it
    /// to the first item; a close that was asked for is said once it is done.
    pub(super) fn running_changed(&mut self, ctx: &mut Ctx, app_ids: &[String]) {
        let open = self.show_still_open(ctx);
        // The app ended by itself while its close question was open.
        if !open && self.view == View::CloseApp {
            self.go(ctx, View::Menu);
        }
        if !open && self.on_close && self.view == View::Menu {
            self.on_close = false;
            ctx.focus_item(RENAME_TILE);
        }
        if let Some(id) = self.closing.take_if(|id| !app_ids.contains(id)) {
            let name = ctx.shared.find_tile(&id).map(|t| t.name.clone()).unwrap_or_default();
            self.set_status(ctx, &format!("{name} is closed."), false);
        }
    }

    /// The tile's row (its title for the row actions; empty: the tile is in
    /// no row) and the other rows it can move to. The row it was chosen in
    /// wins; after a move, the row that holds it now.
    pub(super) fn show_row(&mut self, ctx: &Ctx) {
        if let Some(id) = self.tile_id.as_deref() {
            let holds = |r: &crate::data::Row| r.tiles.iter().any(|t| t.id == id && t.action == TileAction::App);
            if !self.row(ctx).is_some_and(holds) {
                let found = ctx.shared.rows.iter().find(|r| holds(r)).map(|r| r.id.clone());
                self.row_id = found.or(self.row_id.take());
            }
        }
        let title = self.row(ctx).map(|r| r.title.clone()).unwrap_or_default();
        let others: Vec<&crate::data::Row> =
            ctx.shared.rows.iter().filter(|r| Some(r.id.as_str()) != self.row_id.as_deref()).collect();
        self.other_rows = others.iter().map(|r| r.id.clone()).collect();
        let s = state(ctx);
        s.set_row_title(title.into());
        s.set_other_rows(model(others.iter().map(|r| r.title.as_str().into()).collect()));
        s.set_can_remove_row(ctx.shared.rows.len() > 1);
        s.set_row_most_used(self.most_used(ctx));
    }

    /// Whether the tile's row is sorted by use, as rows.json says (the rows
    /// reload, with the order, before a change is said).
    pub(super) fn most_used(&self, ctx: &Ctx) -> bool {
        self.row(ctx).is_some_and(|r| r.most_used)
    }

    /// Sends a row or tile change; its words show once the daemon has saved it.
    pub(super) fn send_pending(&mut self, ctx: &mut Ctx, message: UiMessage, pending: Pending) {
        self.pending.push_back(pending);
        self.set_status(ctx, "", false);
        ctx.send(message);
    }

    /// Where the tile is in its row: (place among the row's app tiles, how many).
    pub(super) fn place(&self, ctx: &Ctx) -> Option<(usize, usize)> {
        let id = self.tile_id.as_deref()?;
        let apps: Vec<&str> =
            self.row(ctx)?.tiles.iter().filter(|t| t.action == TileAction::App).map(|t| t.id.as_str()).collect();
        Some((apps.iter().position(|a| *a == id)?, apps.len()))
    }

    /// Move left (`by` -1) or right (1) along the row. The item keeps the
    /// focus, so OK again moves it on; at the end of the row it says so.
    /// The move is relative: the daemon resolves it against rows.json (past
    /// tiles that do not load), so quick presses each move it once more.
    pub(super) fn move_along(&mut self, ctx: &mut Ctx, app_id: String, by: i32) {
        let (Some(row_id), Some((at, count))) = (self.row_id.clone(), self.place(ctx)) else { return };
        if self.most_used(ctx) {
            self.set_status(ctx, "This row is sorted by use; choose In your own order to move tiles.", false);
            return;
        }
        let name = self.tile_name(ctx);
        let to = at as i64 + i64::from(by);
        if to < 0 || to >= count as i64 {
            let end = if by < 0 { "first" } else { "last" };
            self.set_status(ctx, &format!("{name} is already {end} in its row."), false);
            return;
        }
        let way = if by < 0 { "left" } else { "right" };
        let message = UiMessage::MoveApp { app_id, row_id, index: None, by: Some(by) };
        self.send_pending(ctx, message, Pending::rows(format!("{name} moved {way}.")));
    }

    /// Move the tile's row up (`by` -1) or down (1). From a tile's menu the
    /// row moves past the next row home shows (home hides rows with no
    /// tile); the Rows list shows every row, so there it moves one place.
    pub(super) fn move_row(&mut self, ctx: &mut Ctx, by: i32) {
        let Some(row_id) = self.row_id.clone() else { return };
        let past_hidden = self.tile_id.is_some();
        let rows = &ctx.shared.rows;
        let Some(at) = rows.iter().position(|r| r.id == row_id) else { return };
        let counts = |r: &crate::data::Row| {
            !past_hidden || r.tiles.iter().any(|t| t.action != TileAction::Screen("settings".into()))
        };
        let neighbour = if by < 0 { rows[..at].iter().any(counts) } else { rows[at + 1..].iter().any(counts) };
        if !neighbour {
            let end = if by < 0 { "at the top" } else { "at the bottom" };
            self.set_status(ctx, &format!("This row is already {end}."), false);
            return;
        }
        let way = if by < 0 { "up" } else { "down" };
        let said = Pending::rows(format!("The row moved {way}."));
        self.send_pending(ctx, UiMessage::MoveRow { row_id, by, past_hidden }, said);
    }

    /// Order by use: the row in the person's own order or most used first.
    /// Shown chosen once the daemon has saved it; the home screen re-sorts
    /// when it next starts from its first item.
    pub(super) fn set_order(&mut self, ctx: &mut Ctx, order: RowOrder) {
        let Some(row_id) = self.row_id.clone() else { return };
        let most_used = order == RowOrder::MostUsed;
        let said = if most_used {
            "The most used tiles come first from the next time home opens."
        } else {
            "The row keeps your own order."
        };
        let pending = Pending { order: Some((row_id.clone(), most_used)), ..Pending::rows(said) };
        self.send_pending(ctx, UiMessage::SetRowOrder { row_id, order }, pending);
    }

    pub(super) fn row<'a>(&self, ctx: &'a Ctx) -> Option<&'a crate::data::Row> {
        let id = self.row_id.as_deref()?;
        ctx.shared.rows.iter().find(|r| r.id == id)
    }

    pub(super) fn tile_name(&self, ctx: &Ctx) -> String {
        self.tile_id.as_deref().and_then(|id| ctx.shared.find_tile(id)).map(|t| t.name.clone()).unwrap_or_default()
    }

    /// A name typed for the tile or the row: 1 to 40 characters.
    pub(super) fn checked_name(&self, ctx: &Ctx, text: &str) -> Option<String> {
        let name = text.trim();
        let problem = if name.is_empty() {
            "A name needs at least one letter."
        } else if name.chars().count() > launcher_core::apps::MAX_NAME_CHARS {
            "That name is too long. Use 40 characters or fewer."
        } else {
            return Some(name.to_string());
        };
        self.set_status(ctx, problem, true);
        None
    }

    /// Back from the tile menu: home when it was opened there, else all tiles.
    pub(super) fn leave_menu(&mut self, ctx: &mut Ctx) {
        if self.from_home {
            ctx.close();
        } else {
            self.go(ctx, View::Tiles);
        }
    }
}
