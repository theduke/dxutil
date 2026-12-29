//! Where in a target the pointer is. Plain arithmetic.
use super::DropPlaces;
use crate::dom::{Axis, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropPlace {
    Before,
    Into,
    After,
}

/// The place that the pointer means, and the one to ask for if nothing can go there. `None` if
/// the target has no places.
pub(crate) fn place_at(
    rect: Rect,
    x: f64,
    y: f64,
    places: DropPlaces,
    axis: Axis,
) -> Option<(DropPlace, Option<DropPlace>)> {
    let part = match axis {
        Axis::Horizontal => (x - rect.x) / rect.width.max(1.0),
        Axis::Vertical => (y - rect.y) / rect.height.max(1.0),
    };
    let side = if part < 0.5 {
        DropPlace::Before
    } else {
        DropPlace::After
    };
    match (places.between, places.into) {
        (false, false) => None,
        (false, true) => Some((DropPlace::Into, None)),
        (true, false) => Some((side, None)),
        (true, true) if (0.28..0.72).contains(&part) => Some((DropPlace::Into, Some(side))),
        (true, true) => Some((side, Some(DropPlace::Into))),
    }
}

#[cfg(test)]
mod tests {
    use super::{DropPlace::*, *};

    #[test]
    fn the_place_follows_from_the_pointer() {
        let rect = Rect {
            x: 100.0,
            y: 100.0,
            width: 200.0,
            height: 100.0,
        };
        let both = (true, true);
        for ((between, into), axis, (x, y), expected) in [
            (
                both,
                Axis::Vertical,
                (150.0, 110.0),
                Some((Before, Some(Into))),
            ),
            (
                both,
                Axis::Vertical,
                (150.0, 140.0),
                Some((Into, Some(Before))),
            ),
            (
                both,
                Axis::Vertical,
                (150.0, 160.0),
                Some((Into, Some(After))),
            ),
            (
                both,
                Axis::Vertical,
                (150.0, 190.0),
                Some((After, Some(Into))),
            ),
            (
                (true, false),
                Axis::Vertical,
                (150.0, 149.0),
                Some((Before, None)),
            ),
            (
                (true, false),
                Axis::Horizontal,
                (250.0, 110.0),
                Some((After, None)),
            ),
            (
                (false, true),
                Axis::Vertical,
                (150.0, 101.0),
                Some((Into, None)),
            ),
            ((false, false), Axis::Vertical, (150.0, 101.0), None),
        ] {
            let places = DropPlaces { between, into };
            assert_eq!(place_at(rect, x, y, places, axis), expected, "{x} {y}");
        }
    }
}
