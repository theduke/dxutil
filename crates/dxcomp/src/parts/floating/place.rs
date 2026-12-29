//! Where an overlay goes, as a plain function for all who draw one.
use crate::dom::Rect;

/// The side of the anchor that an overlay is on, if there is room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Below,
    Above,
    /// After the anchor in reading direction, as a submenu.
    Right,
    Left,
}

impl Side {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Below => "below",
            Self::Above => "above",
            Self::Right => "right",
            Self::Left => "left",
        }
    }

    const fn opposite(self) -> Self {
        match self {
            Self::Below => Self::Above,
            Self::Above => Self::Below,
            Self::Right => Self::Left,
            Self::Left => Self::Right,
        }
    }

    const fn is_vertical(self) -> bool {
        matches!(self, Self::Below | Self::Above)
    }
}

/// Which edges of anchor and overlay are in line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

/// The room that stays free at the edges of the window.
pub(crate) const EDGE: f64 = 8.0;

/// The result of [`place`], in the coordinates of its arguments.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub x: f64,
    pub y: f64,
    /// The side it is on in the end.
    pub side: Side,
    /// The content scrolls if it is higher.
    pub max_height: f64,
}

/// Places an overlay of the natural size `(width, height)` at `anchor`, `gap` pixels away.
///
/// It goes to the other side if it does not fit on the wanted one and there is more room, is
/// moved along the anchor to stay in `view`, and is made lower as the last resort.
pub fn place(
    anchor: Rect,
    (width, height): (f64, f64),
    view: Rect,
    side: Side,
    align: Align,
    gap: f64,
) -> Placement {
    let room = |side: Side| {
        let room = match side {
            Side::Below => view.bottom() - anchor.bottom(),
            Side::Above => anchor.y - view.y,
            Side::Right => view.right() - anchor.right(),
            Side::Left => anchor.x - view.x,
        };
        // An anchor that is scrolled out of view does not make more room than there is.
        let limit = if side.is_vertical() {
            view.height
        } else {
            view.width
        };
        (room - gap - EDGE).clamp(0.0, (limit - 2.0 * EDGE).max(0.0))
    };
    let needed = if side.is_vertical() { height } else { width };
    let other = side.opposite();
    let side = if room(side) >= needed || room(side) >= room(other) {
        side
    } else {
        other
    };

    let whole = (view.height - 2.0 * EDGE).max(0.0);
    let max_height = if side.is_vertical() {
        room(side)
    } else {
        whole
    };
    let height = height.min(max_height);
    let aligned = |start: f64, length: f64, own: f64| match align {
        Align::Start => start,
        Align::Center => start + (length - own) / 2.0,
        Align::End => start + length - own,
    };
    let (x, y) = match side {
        Side::Below => (
            aligned(anchor.x, anchor.width, width),
            anchor.bottom() + gap,
        ),
        Side::Above => (
            aligned(anchor.x, anchor.width, width),
            anchor.y - gap - height,
        ),
        Side::Right => (
            anchor.right() + gap,
            aligned(anchor.y, anchor.height, height),
        ),
        Side::Left => (
            anchor.x - gap - width,
            aligned(anchor.y, anchor.height, height),
        ),
    };
    // The start wins if it is larger than the view.
    let inside =
        |value: f64, start: f64, end: f64, own: f64| value.min(end - EDGE - own).max(start + EDGE);
    Placement {
        x: inside(x, view.x, view.right(), width),
        y: inside(y, view.y, view.bottom(), height),
        side,
        max_height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_in_view_next_to_its_anchor() {
        let view = Rect {
            x: 0.0,
            y: 0.0,
            width: 1000.0,
            height: 600.0,
        };
        let anchor = |x, y| Rect {
            x,
            y,
            width: 100.0,
            height: 30.0,
        };
        let small = (200.0, 150.0);
        use {Align::*, Side::*};
        for (name, anchor, size, side, align, expected) in [
            (
                "fits",
                anchor(50.0, 50.0),
                small,
                Below,
                Start,
                (50.0, 86.0, Below, 506.0),
            ),
            (
                "end",
                anchor(500.0, 50.0),
                small,
                Below,
                End,
                (400.0, 86.0, Below, 506.0),
            ),
            (
                "center",
                anchor(500.0, 50.0),
                small,
                Below,
                Center,
                (450.0, 86.0, Below, 506.0),
            ),
            (
                "right edge",
                anchor(880.0, 50.0),
                small,
                Below,
                Start,
                (792.0, 86.0, Below, 506.0),
            ),
            (
                "flips up",
                anchor(50.0, 500.0),
                small,
                Below,
                Start,
                (50.0, 344.0, Above, 486.0),
            ),
            (
                "flips down",
                anchor(50.0, 40.0),
                small,
                Above,
                Start,
                (50.0, 76.0, Below, 516.0),
            ),
            // Too high for both sides: the larger one, and it scrolls.
            (
                "too high",
                anchor(50.0, 200.0),
                (200.0, 900.0),
                Below,
                Start,
                (50.0, 236.0, Below, 356.0),
            ),
            (
                "submenu",
                anchor(50.0, 500.0),
                small,
                Right,
                Start,
                (156.0, 442.0, Right, 584.0),
            ),
            (
                "submenu flips",
                anchor(800.0, 50.0),
                small,
                Right,
                Start,
                (594.0, 50.0, Left, 584.0),
            ),
            // The anchor is scrolled away, the overlay is not.
            (
                "gone",
                anchor(50.0, -400.0),
                small,
                Below,
                Start,
                (50.0, 8.0, Below, 584.0),
            ),
        ] {
            let got = place(anchor, size, view, side, align, 6.0);
            assert_eq!((got.x, got.y, got.side, got.max_height), expected, "{name}");
        }
    }

    #[test]
    fn respects_a_view_above_an_on_screen_keyboard() {
        let view = Rect {
            x: 0.0,
            y: 100.0,
            width: 390.0,
            height: 300.0,
        };
        let got = place(
            Rect::point(20.0, 360.0),
            (300.0, 200.0),
            view,
            Side::Below,
            Align::Start,
            6.0,
        );
        assert_eq!((got.y, got.side), (154.0, Side::Above));
    }
}
