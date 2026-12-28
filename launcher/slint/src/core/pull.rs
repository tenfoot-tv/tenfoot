//! What a finger can drag: every row and page on screen that slides
//! (`PullMark` in ui/core/focus.slint). Plain Rust; the walk reports them
//! (walk.rs), and the app moves the one under the finger (app/pull.rs).

use super::navigation::Rect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

/// A row or a page that slides, and the area a finger drags it in.
#[derive(Clone, Debug, PartialEq)]
pub struct Pull {
    pub key: String,
    pub axis: Axis,
    pub area: Rect,
    /// Where it stands, between 0 and `most`.
    pub at: f32,
    pub most: f32,
}

impl Pull {
    /// Reads what a `PullMark` writes: "tenfoot-pull <x|y> <at> <most> <key>".
    pub fn read(text: &str, area: Rect) -> Option<Pull> {
        let mut parts = text.strip_prefix("tenfoot-pull ")?.splitn(4, ' ');
        let axis = match parts.next()? {
            "x" => Axis::X,
            "y" => Axis::Y,
            _ => return None,
        };
        let at: f32 = parts.next()?.parse().ok()?;
        let most: f32 = parts.next()?.parse().ok()?;
        let most = most.max(0.0);
        Some(Pull { key: parts.next()?.to_owned(), axis, area, at: at.clamp(0.0, most), most })
    }

    /// Moves it on by `way` (a finger going up or left moves it on). False
    /// when it stands at that end already.
    pub fn by(&mut self, way: f32) -> bool {
        let to = (self.at + way).clamp(0.0, self.most);
        let moved = to != self.at;
        self.at = to;
        moved
    }
}

/// The one a finger at `x`, `y` drags along `axis`: the last in the tree,
/// which is drawn over the others.
pub fn under(pulls: Vec<Pull>, axis: Axis, x: f32, y: f32) -> Option<Pull> {
    let inside = |r: &Rect| (r.x..=r.x + r.width).contains(&x) && (r.y..=r.y + r.height).contains(&y);
    pulls.into_iter().rev().find(|p| p.axis == axis && inside(&p.area))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pull(text: &str, y: f32) -> Pull {
        Pull::read(text, Rect::new(0.0, y, 100.0, 50.0)).expect(text)
    }

    #[test]
    fn a_mark_reads_back_and_never_stands_past_its_ends() {
        let p = pull("tenfoot-pull x 12.5 300 row-1", 0.0);
        assert_eq!((p.key.as_str(), p.axis, p.at, p.most), ("row-1", Axis::X, 12.5, 300.0));
        let fits = pull("tenfoot-pull y 0 -40 page", 0.0);
        assert_eq!((fits.at, fits.most), (0.0, 0.0));
        for wrong in ["tenfoot-glide 1 2", "tenfoot-pull z 0 1 a", "tenfoot-pull x 0 1", "tenfoot-pull x a 1 b"] {
            assert_eq!(Pull::read(wrong, Rect::new(0.0, 0.0, 1.0, 1.0)), None, "{wrong}");
        }
    }

    #[test]
    fn it_follows_the_finger_and_stops_at_its_ends() {
        let mut p = pull("tenfoot-pull x 0 100 row", 0.0);
        assert!(!p.by(-10.0));
        assert!(p.by(60.0));
        assert!(p.by(60.0));
        assert_eq!(p.at, 100.0);
        assert!(!p.by(1.0));
    }

    #[test]
    fn a_finger_drags_what_is_under_it_along_its_way() {
        let all = || {
            vec![
                pull("tenfoot-pull y 0 9 page", 0.0),
                pull("tenfoot-pull x 0 9 row", 0.0),
                pull("tenfoot-pull x 0 9 low", 60.0),
            ]
        };
        let key = |axis, y| under(all(), axis, 10.0, y).map(|p| p.key);
        assert_eq!(key(Axis::X, 20.0).as_deref(), Some("row"));
        assert_eq!(key(Axis::X, 70.0).as_deref(), Some("low"));
        assert_eq!(key(Axis::Y, 20.0).as_deref(), Some("page"));
        assert_eq!(key(Axis::Y, 70.0), None);
    }
}
