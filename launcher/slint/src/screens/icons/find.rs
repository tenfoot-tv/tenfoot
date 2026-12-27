//! Finding a tile's picture by name (owner, 20 December 2026): App logos
//! (Simple Icons, shipped with Tenfoot, searched here as the person types)
//! and Find a picture online (Iconify; asked once, and only the daemon goes
//! online, CONTRIBUTING.md rule 1).

use std::rc::Rc;

use launcher_core::icons::iconify::{self, FoundIcon};
use launcher_core::icons::logos::LogoPack;
use slint::Model;

use super::*;

/// The search fields: OK opens the keyboard at the bottom (`TextMode::Search`).
pub(super) const LOGO_SEARCH: &str = "icons-logo-search";
pub(super) const ONLINE_SEARCH: &str = "icons-online-search";
/// A logo of the results: "icons-logo-<slug>"; a picture found online: "icons-found-<index>".
pub(super) const LOGO: &str = "icons-logo-";
pub(super) const FOUND: &str = "icons-found-";
/// The question before the first online search, and its answers.
pub(super) const ONLINE: &str = "icons-online";
pub(super) const ONLINE_OK: &str = "icons-online-ok";
pub(super) const ONLINE_NO: &str = "icons-online-no";
/// At most this many results show (four rows of six).
const SHOWN: usize = 24;

impl Icons {
    /// The app logos, read once (about 3,300 Simple Icons drawings).
    pub(super) fn logo_pack(&mut self) -> Option<Rc<LogoPack>> {
        if self.logos.is_none() {
            self.logos = LogoPack::load().map(Rc::new);
        }
        self.logos.clone()
    }

    /// The logo colours as the tokens say: white on a dark plate.
    pub(super) fn logo_colours(ctx: &Ctx) -> (HexColor, HexColor) {
        let t = ctx.ui.global::<IconsTokens>();
        (hex(t.get_logo_ink()), hex(t.get_logo_plate()))
    }

    /// "Netflix, YouTube and 3,300 more" beside App logos (rounded down).
    pub(super) fn logo_count(&mut self) -> String {
        let Some(pack) = self.logo_pack() else { return String::new() };
        let more = pack.len().saturating_sub(2) / 100 * 100;
        if more == 0 {
            return String::new();
        }
        let thousands = more / 1000;
        let rest = more % 1000;
        let number = if thousands > 0 { format!("{thousands},{rest:03}") } else { rest.to_string() };
        format!("Netflix, YouTube and {number} more")
    }

    /// The App logos view: what was typed, the count and the logos found.
    pub(super) fn show_logos(&mut self, ctx: &Ctx) {
        let query = self.logo_query.clone();
        let s = state(ctx);
        s.set_query(query.as_str().into());
        let Some(pack) = self.logo_pack() else {
            s.set_found(model(Vec::new()));
            s.set_found_count("".into());
            s.set_found_note("The app logos are missing. Reinstall Tenfoot to get them back.".into());
            s.set_found_problem(true);
            return;
        };
        let (logos, total) = pack.search(&query, SHOWN);
        let items: Vec<PictureData> = logos
            .iter()
            .map(|logo| PictureData {
                name: logo.slug.as_str().into(),
                label: breakable(&logo.title).into(),
                image: self.logo_image(&logo.slug, || logo.svg(&HexColor::parse("#000000").expect("black"), None)),
            })
            .collect();
        s.set_found_count(if query.trim().is_empty() { "".into() } else { found_words(total).into() });
        s.set_found_note(if query.trim().is_empty() || total > 0 {
            "These logos come with Tenfoot, so they work without internet.".into()
        } else {
            "No logo has that name. Try a shorter word.".into()
        });
        s.set_found_problem(false);
        s.set_found(model(items));
    }

    /// A logo drawn once and kept: the grid is redrawn on every letter typed.
    fn logo_image(&mut self, key: &str, svg: impl FnOnce() -> String) -> Image {
        self.drawn.entry(key.to_string()).or_insert_with(|| crate::icons::image(&svg())).clone()
    }

    /// The online view: the word, the count and what Iconify found.
    pub(super) fn show_online(&mut self, ctx: &Ctx) {
        let s = state(ctx);
        s.set_query(self.online_query.as_str().into());
        let black = HexColor::parse("#000000").expect("black");
        let found = self.found.clone();
        let items: Vec<PictureData> = found
            .iter()
            .enumerate()
            .map(|(i, f)| PictureData {
                name: i.to_string().into(),
                label: breakable(&f.name).into(),
                image: self.logo_image(&f.id, || iconify::on_plate(&f.svg, &black, None)),
            })
            .collect();
        let (count, note, problem) = match self.online_state {
            OnlineState::Idle => (
                String::new(),
                "From Iconify.design, free icons on the internet. Only the word you type is sent.",
                false,
            ),
            OnlineState::Asking => (String::new(), "Searching…", false),
            OnlineState::Answered if found.is_empty() => {
                (found_words(0), "Nothing found for that word. Try another one, in English.", false)
            }
            OnlineState::Answered => (
                found_words(found.len()),
                "From Iconify.design, free icons on the internet. Only the word you type is sent.",
                false,
            ),
            OnlineState::Unreachable => (
                String::new(),
                "Pictures from the internet are not available now. Check the network, then try again.",
                true,
            ),
        };
        s.set_found_count(count.into());
        s.set_found_note(note.into());
        s.set_found_problem(problem);
        s.set_found(model(items));
    }

    /// Find a picture online is offered only while the internet answers.
    pub(super) fn show_online_choice(&self, ctx: &Ctx) {
        let s = state(ctx);
        s.set_online_shown(ctx.shared.network.as_ref().is_some_and(|n| n.internet));
        s.set_online_ok(self.online_ok);
    }

    /// OK on Find a picture online: the question the first time, else the search.
    pub(super) fn open_online(&mut self, ctx: &mut Ctx) {
        if self.online_ok {
            self.go(ctx, View::Online);
        } else {
            self.go(ctx, View::OnlineAsk);
        }
    }

    /// "OK, search online": remembered by the daemon; the search opens.
    pub(super) fn allow_online(&mut self, ctx: &mut Ctx) {
        self.online_ok = true;
        self.allowing = true;
        self.show_online_choice(ctx);
        self.ask(ctx, IconsRequest::AllowOnline);
        self.go(ctx, View::Online);
    }

    /// The keyboard for a search field, at the bottom of the screen.
    pub(super) fn type_search(&self, ctx: &mut Ctx, key: &'static str) {
        let (title, initial) = if key == LOGO_SEARCH {
            (format!("App logos for {}", self.tile_name(ctx)), self.logo_query.clone())
        } else {
            (format!("Find a picture online for {}", self.tile_name(ctx)), self.online_query.clone())
        };
        ctx.request_text(TextRequest { key: key.into(), mode: TextMode::Search, title, initial, max_len: Some(40) });
    }

    /// Typing in a search field. Logos update with every letter; the online
    /// search is sent when the person chooses Done (one request, not one a letter).
    pub(super) fn searched(&mut self, ctx: &mut Ctx, key: &str, text: &str, done: bool) -> bool {
        match key {
            LOGO_SEARCH => {
                self.logo_query = text.to_string();
                self.show_logos(ctx);
                if done && state(ctx).get_found().row_count() > 0 {
                    ctx.focus_item(&first_logo(&state(ctx)));
                }
            }
            ONLINE_SEARCH => {
                self.online_query = iconify::clean_query(text);
                if done && !self.online_query.is_empty() {
                    self.found.clear();
                    self.online_state = OnlineState::Asking;
                    self.show_online(ctx);
                    let query = self.online_query.clone();
                    self.ask(ctx, IconsRequest::Search { query });
                } else {
                    self.show_online(ctx);
                }
            }
            _ => return false,
        }
        true
    }

    /// The daemon's `found`: shown when it answers the word asked last.
    pub(super) fn found_reply(&mut self, ctx: &mut Ctx, query: String, icons: Vec<FoundIcon>, reachable: bool) {
        if query != self.online_query {
            return;
        }
        self.found = icons;
        self.online_state = if reachable { OnlineState::Answered } else { OnlineState::Unreachable };
        if self.view == View::Online {
            self.show_online(ctx);
            if !self.found.is_empty() {
                ctx.focus_item(&format!("{FOUND}0"));
            }
        }
    }

    /// OK on a logo: saved straight away, as Tenfoot's pictures are.
    pub(super) fn choose_logo(&mut self, ctx: &mut Ctx, app_id: String, slug: &str) {
        let (ink, plate) = Self::logo_colours(ctx);
        let pick = IconPick::Logo { name: slug.to_string(), ink, plate };
        self.ask(ctx, IconsRequest::Set { app_id, pick, crop: Crop::default() });
    }

    /// OK on a picture found online: the crop view, as a photo does.
    pub(super) fn choose_found(&mut self, ctx: &mut Ctx, index: usize) {
        let Some(found) = self.found.get(index) else { return };
        let (ink, plate) = Self::logo_colours(ctx);
        let pick = IconPick::Online { id: found.id.clone(), ink, plate };
        self.preview(ctx, pick, BrowseWant::Picture, Crop::default(), true);
    }
}

/// Where the online search stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum OnlineState {
    /// Nothing asked yet.
    #[default]
    Idle,
    Asking,
    Answered,
    /// Iconify could not be reached.
    Unreachable,
}

/// "10 found", "1 found", "None found".
fn found_words(n: usize) -> String {
    if n == 0 { "None found".into() } else { format!("{n} found") }
}

/// A name that may break inside a long word (a zero-width space after every
/// ten letters of a word longer than twelve), so it wraps under its logo at
/// any text size instead of being cut off.
fn breakable(name: &str) -> String {
    name.split(' ')
        .map(|word| {
            let letters: Vec<char> = word.chars().collect();
            if letters.len() <= 12 {
                return word.to_string();
            }
            letters.chunks(10).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("\u{200b}")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The focus id of the first logo in the grid.
fn first_logo(s: &IconsState) -> String {
    let first = s.get_found().row_data(0).map(|p| p.name.to_string());
    format!("{LOGO}{}", first.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_read_plainly() {
        assert_eq!(found_words(0), "None found");
        assert_eq!(found_words(1), "1 found");
        assert_eq!(found_words(10), "10 found");
    }

    #[test]
    fn only_long_words_may_break() {
        assert_eq!(breakable("VLC media player"), "VLC media player");
        assert_eq!(breakable("Crunchyroll"), "Crunchyroll");
        assert_eq!(breakable("Elasticsearchengine"), "Elasticsea\u{200b}rchengine");
    }
}
