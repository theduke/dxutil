//! What stands before an item of a numbered list.

/// The number of an item: `1.`, inside of another list `a.`, and inside of that `i.`; deeper
/// lists begin again with numbers.
pub fn list_marker(number: u64, depth: usize) -> String {
    let marker = match depth % 3 {
        1 => letters(number),
        2 => roman(number),
        _ => None,
    };
    format!("{}.", marker.unwrap_or_else(|| number.to_string()))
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
    use super::list_marker;

    #[test]
    fn numbers_change_with_the_depth_of_the_list() {
        for (number, depth, marker) in [
            (3, 0, "3."),
            (2, 1, "b."),
            (27, 1, "aa."),
            (49, 2, "xlix."),
            (2, 3, "2."),
            // What has no letters or signs stays a number.
            (0, 1, "0."),
            (4000, 2, "4000."),
        ] {
            assert_eq!(
                list_marker(number, depth),
                marker,
                "{number} at depth {depth}"
            );
        }
    }
}
