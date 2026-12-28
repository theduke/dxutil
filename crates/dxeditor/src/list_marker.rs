//! What stands before an item of a numbered list.

/// How many numbered lists are around a block. Other blocks do not count: a list in a toggle or
/// below a bullet begins with `1.`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ListDepth(usize);

impl ListDepth {
    /// For the blocks inside of a block that stands here.
    pub fn inside(self, of_numbered: bool) -> Self {
        Self(self.0 + usize::from(of_numbered))
    }

    /// The number of an item here: `1.`, inside of another numbered list `a.`, and inside of
    /// that `i.`; deeper lists begin again with numbers.
    pub fn marker(self, number: u64) -> String {
        let marker = match self.0 % 3 {
            1 => letters(number),
            2 => roman(number),
            _ => None,
        };
        format!("{}.", marker.unwrap_or_else(|| number.to_string()))
    }
}

/// `a` to `z`, then `aa`. Letters have no zero.
fn letters(mut number: u64) -> Option<String> {
    if number == 0 {
        return None;
    }
    let mut letters = Vec::new();
    while number > 0 {
        number -= 1;
        letters.push(char::from(b'a' + (number % 26) as u8));
        number /= 26;
    }
    Some(letters.into_iter().rev().collect())
}

fn roman(mut number: u64) -> Option<String> {
    const SIGNS: [(u64, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    if !(1..4000).contains(&number) {
        return None;
    }
    let mut signs = String::new();
    for (value, sign) in SIGNS {
        while number >= value {
            signs.push_str(sign);
            number -= value;
        }
    }
    Some(signs)
}

#[cfg(test)]
mod tests {
    use super::ListDepth;

    #[test]
    fn numbers_change_with_the_numbered_lists_around() {
        const TOGGLE: bool = false;
        const NUMBERED: bool = true;
        for (number, around, marker) in [
            (3, &[][..], "3."),
            (2, &[NUMBERED], "b."),
            (2, &[TOGGLE], "2."),
            (2, &[NUMBERED, TOGGLE], "b."),
            (27, &[TOGGLE, NUMBERED], "aa."),
            (49, &[NUMBERED, NUMBERED], "xlix."),
            (2, &[NUMBERED, NUMBERED, NUMBERED], "2."),
            // What has no letters or signs stays a number.
            (0, &[NUMBERED], "0."),
            (4000, &[NUMBERED, NUMBERED], "4000."),
        ] {
            let depth =
                (around.iter()).fold(ListDepth::default(), |depth, block| depth.inside(*block));
            assert_eq!(depth.marker(number), marker, "{number} in {around:?}");
        }
    }
}
