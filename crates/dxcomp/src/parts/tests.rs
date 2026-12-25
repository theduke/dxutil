use super::badge::count_text;
use super::segmented::next_option;
use super::*;

fn render(app: fn() -> Element) -> String {
    let mut dom = VirtualDom::new(app);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

#[test]
fn arrow_keys_go_around_past_disabled_options() {
    let enabled = [false, true, false, true];
    for (from, key, expected) in [
        (1, Key::ArrowRight, Some(3)),
        (3, Key::ArrowDown, Some(1)),
        (1, Key::ArrowLeft, Some(3)),
        (3, Key::Home, Some(1)),
        (1, Key::End, Some(3)),
        (1, Key::Enter, None),
    ] {
        assert_eq!(next_option(from, &key, &enabled), expected, "{from} {key}");
    }
    assert_eq!(next_option(0, &Key::ArrowRight, &[false, false]), None);
}

#[test]
fn counts_are_grouped_and_capped() {
    for (value, max, expected) in [
        (0, None, "0"),
        (999, None, "999"),
        (1204, None, "1,204"),
        (1_234_567, None, "1,234,567"),
        (99, Some(99), "99"),
        (100, Some(99), "99+"),
        (5000, Some(1000), "1,000+"),
    ] {
        assert_eq!(count_text(value, max), expected);
    }
}

/// A control that cannot be used right now stays reachable if there is something to learn
/// from it, and a link without permission has no address to open.
#[test]
fn blocked_controls_stay_reachable_only_with_a_reason() {
    /// What to draw, what its markup must have, and what it must not have.
    type Case = (
        fn() -> Element,
        &'static [&'static str],
        &'static [&'static str],
    );
    let cases: [Case; 4] = [
        (
            || rsx! { Button { disabled: true, "Save" } },
            &["disabled=true"],
            &["aria-disabled"],
        ),
        (
            || rsx! { Button { disabled: true, reason: "Read only", "Save" } },
            &["aria-disabled", "Read only"],
            &[" disabled"],
        ),
        (
            || rsx! { Button { pending: true, disabled: true, "Save" } },
            &["aria-disabled", "aria-busy"],
            &[" disabled"],
        ),
        (
            || rsx! { Button { disabled: true, to: NavigationTarget::from("https://example.com"), "Open" } },
            &["aria-disabled", "role=\"link\""],
            &["href", "tabindex"],
        ),
    ];
    for (app, present, absent) in cases {
        let html = render(app);
        for text in present {
            assert!(html.contains(text), "{text} missing in {html}");
        }
        for text in absent {
            assert!(!html.contains(text), "{text} in {html}");
        }
    }
}
