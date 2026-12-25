use dioxus::prelude::*;
use dioxus_icons::lucide::{ChevronLeft, ChevronRight};

use super::badge::count_text;
use super::{Icon, IconButton, Size};

/// Leads through numbered pages, for content where the place matters. A list that only goes on
/// loads more by itself.
#[component]
pub fn Pager(
    /// Names it for assistive technology, for example "Pages of the audit log".
    label: String,
    /// The first page is 1.
    page: usize,
    pages: usize,
    on_page: Callback<usize>,
    /// The new page is on its way.
    #[props(default)]
    pending: bool,
) -> Element {
    rsx! {
        nav { class: "dxc-pager", aria_label: label, aria_busy: pending.then_some("true"),
            IconButton {
                label: "Previous page", icon: Icon(|| rsx! { ChevronLeft {} }), size: Size::Small,
                disabled: page <= 1, onclick: move |_| on_page.call(page - 1),
            }
            // In a narrow container this takes the place of the numbers.
            span { class: "dxc-pager-short", {format!("{} of {}", count_text(page, None), count_text(pages, None))} }
            for (index, item) in page_items(page, pages).into_iter().enumerate() {
                if let Some(number) = item {
                    button {
                        key: "{number}",
                        class: "dxc-page",
                        r#type: "button",
                        aria_label: "Page {number}",
                        aria_current: (number == page).then_some("page"),
                        onclick: move |_| if number != page { on_page.call(number) },
                        {count_text(number, None)}
                    }
                } else {
                    span { key: "gap-{index}", class: "dxc-page-gap", aria_hidden: "true", "…" }
                }
            }
            IconButton {
                label: "Next page", icon: Icon(|| rsx! { ChevronRight {} }), size: Size::Small,
                disabled: page >= pages, onclick: move |_| on_page.call(page + 1),
            }
        }
    }
}

/// The numbers to show, with `None` for a gap. Always seven places once there are more pages,
/// so that the buttons stay under the pointer.
fn page_items(page: usize, pages: usize) -> Vec<Option<usize>> {
    if pages <= 7 {
        return (1..=pages).map(Some).collect();
    }
    let page = page.clamp(1, pages);
    let mut items = vec![Some(1)];
    if page <= 4 {
        items.extend((2..=5).map(Some));
        items.push(None);
    } else if page >= pages - 3 {
        items.push(None);
        items.extend((pages - 4..pages).map(Some));
    } else {
        items.push(None);
        items.extend((page - 1..=page + 1).map(Some));
        items.push(None);
    }
    items.push(Some(pages));
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_around_the_current_one_and_both_ends_are_shown() {
        let text = |page, pages| {
            let items = page_items(page, pages).into_iter();
            let items = items.map(|item| item.map_or("-".into(), |page| page.to_string()));
            items.collect::<Vec<_>>().join(" ")
        };
        for (page, pages, expected) in [
            (1, 0, ""),
            (2, 7, "1 2 3 4 5 6 7"),
            (1, 9, "1 2 3 4 5 - 9"),
            (4, 9, "1 2 3 4 5 - 9"),
            (5, 9, "1 - 4 5 6 - 9"),
            (6, 9, "1 - 5 6 7 8 9"),
            (99, 9, "1 - 5 6 7 8 9"),
        ] {
            assert_eq!(text(page, pages), expected, "{page} of {pages}");
        }
    }
}
