//! Choosing a tile's picture: our pictures, a photo from a folder, a colour.

use super::*;

impl Icons {
    /// A photo, or a program whose own icon is used, from the file picker.
    pub(super) fn pick(ctx: &mut Ctx, want: BrowseWant) {
        match want {
            BrowseWant::Program => ctx.pick(PICK_PROGRAM, "Choose a program", want),
            _ => ctx.pick(PICK_PICTURE, "Choose a picture", want),
        }
    }

    pub(super) fn preview(&mut self, ctx: &mut Ctx, pick: IconPick, want: BrowseWant, crop: Crop, fresh: bool) {
        let Some(app_id) = self.tile_id.clone() else { return };
        self.crop = crop;
        // A new picture starts blank; a crop change keeps the old preview until the new one arrives.
        if fresh {
            state(ctx).set_has_preview(false);
        }
        self.show_crop(ctx);
        if !matches!(self.view, View::Crop(..)) || fresh {
            self.go(ctx, View::Crop(pick.clone(), want));
        }
        self.ask(ctx, IconsRequest::Preview { app_id, pick, crop });
    }

    pub(super) fn change_crop(&mut self, ctx: &mut Ctx, crop: Crop) {
        if let View::Crop(pick, want) = self.view.clone() {
            self.preview(ctx, pick, want, crop, false);
        }
    }

    pub(super) fn show_crop(&self, ctx: &Ctx) {
        let s = state(ctx);
        s.set_fill(self.crop.mode == FitMode::Fill);
        s.set_can_move(self.crop.mode == FitMode::Fill || self.crop.zoom > 1.0);
    }

    pub(super) fn show_bundled(&mut self, ctx: &Ctx) {
        if self.bundled_images.is_empty() {
            self.bundled_images = BUNDLED.iter().map(|(_, _, svg)| crate::icons::image(svg)).collect();
        }
        let items: Vec<PictureData> = BUNDLED
            .iter()
            .zip(&self.bundled_images)
            .map(|((name, label, _), image)| PictureData {
                name: (*name).into(),
                label: (*label).into(),
                image: image.clone(),
            })
            .collect();
        let rows = rows_of(items, per_row(Self::text_scale(ctx), 6));
        state(ctx).set_bundled(model(rows.into_iter().map(|items| PictureRow { items: model(items) }).collect()));
    }

    /// The label colour with the better contrast, as the daemon picks it.
    /// The colour as the home tile will draw it: its label, the face
    /// (darkened when no label reads on it) and the worst contrast over the
    /// tile's states (review of 12 December, #10: the picker and the tile agree).
    pub(super) fn check_colour(ctx: &Ctx, background: HexColor, token: &str) -> Swatch {
        let (face, label, ratio) = crate::data::tile_as_drawn(ctx.ui, color(&background));
        Swatch { token: token.into(), background, face: hex(face), foreground: hex(label), ratio }
    }

    pub(super) fn swatches(ctx: &Ctx) -> Vec<Swatch> {
        let list = ctx.ui.global::<Tokens>().get_tile_swatches();
        let mut seen = std::collections::HashSet::new();
        slint::Model::iter(&list)
            .enumerate()
            .filter_map(|(i, c)| {
                let h = hex(c);
                seen.insert(h.as_str().to_string())
                    .then(|| Self::check_colour(ctx, h, &format!("tile-swatch-{}", i + 1)))
            })
            .collect()
    }

    pub(super) fn show_colours(&self, ctx: &Ctx) {
        let auto = self.described.as_ref().map(|d| Self::check_colour(ctx, d.auto_background.clone(), "auto"));
        let chosen = self.described.as_ref().map(|d| &d.background);
        let chosen_color = match chosen {
            Some(TileBackground::Color { color }) => Some(color.as_str().to_ascii_lowercase()),
            _ => None,
        };
        let options = Self::swatches(ctx);
        let mut items = vec![SwatchData {
            token: "auto".into(),
            face: auto.as_ref().map(|s| color(&s.face)).unwrap_or_default(),
            fg: auto.as_ref().map(|s| color(&s.foreground)).unwrap_or_default(),
            known: auto.is_some(),
            label: "Automatic".into(),
            note: "From the picture".into(),
            chosen: matches!(chosen, Some(TileBackground::Auto)),
        }];
        for s in &options {
            let is_chosen = chosen_color.as_deref() == Some(&s.background.as_str().to_ascii_lowercase());
            items.push(SwatchData {
                token: s.token.as_str().into(),
                face: color(&s.face),
                fg: color(&s.foreground),
                known: true,
                label: s.verdict().into(),
                note: ratio_text(s.ratio).into(),
                chosen: is_chosen,
            });
        }
        let shown = match self.looking.as_deref() {
            Some("auto") | None => auto.clone(),
            Some(token) => options.iter().find(|s| s.token == token).cloned(),
        };
        // The line says which colour it is about: the chosen one, or the one
        // in focus while the arrows look at the others.
        let shown_is_chosen =
            items.iter().any(|i| i.chosen && Some(i.token.as_str()) == shown.as_ref().map(|s| s.token.as_str()));
        let st = state(ctx);
        match &shown {
            Some(s) => {
                let which = if shown_is_chosen { "Chosen color" } else { "Color in focus" };
                let verdict = s.verdict().to_lowercase();
                let ratio = ratio_text(s.ratio);
                let line = if s.readable() {
                    format!("{which}: {verdict}, {ratio}")
                } else {
                    format!("{which}: {verdict}, {ratio}. Choose another color.")
                };
                st.set_check(line.into());
                st.set_check_problem(!s.readable());
            }
            None => {
                st.set_check("".into());
                st.set_check_problem(false);
            }
        }
        let rows = rows_of(items, per_row(Self::text_scale(ctx), 5));
        st.set_swatches(model(rows.into_iter().map(|items| SwatchRow { items: model(items) }).collect()));
    }
}
