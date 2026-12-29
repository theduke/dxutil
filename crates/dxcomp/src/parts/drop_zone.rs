use dioxus::html::{FileData, HasFileData};
use dioxus::prelude::*;
use dioxus_icons::lucide::{CircleAlert, Upload};

use super::field::use_wiring;
use super::{Icon, IconSlot, Look, Size};
use crate::dom;

/// Which files are taken.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileRules {
    /// Endings and media types as in HTML: `.csv`, `image/png`, `image/*`. Empty for all.
    pub accept: Vec<String>,
    pub max_bytes: Option<u64>,
    pub multiple: bool,
}

impl FileRules {
    /// The files to take, and why the others are not.
    fn sort(&self, files: Vec<FileData>) -> (Vec<FileData>, Option<String>) {
        let mut refused = Vec::new();
        let mut taken: Vec<FileData> = Vec::new();
        for file in files {
            let (name, kind) = (file.name(), file.content_type());
            if let Some(reason) = self.refuses(&name, kind.as_deref(), file.size()) {
                refused.push(reason);
            } else if !self.multiple && !taken.is_empty() {
                refused.push(format!("{name}: only one file is possible"));
            } else {
                taken.push(file);
            }
        }
        let more = refused.len().saturating_sub(3);
        refused.truncate(3);
        if more > 0 {
            refused.push(format!("and {more} more"));
        }
        (taken, (!refused.is_empty()).then(|| refused.join(". ")))
    }

    fn refuses(&self, name: &str, kind: Option<&str>, bytes: u64) -> Option<String> {
        let name_lower = name.to_lowercase();
        let kind = kind.unwrap_or_default().to_lowercase();
        let fits = |rule: &String| {
            let rule = rule.trim().to_lowercase();
            if rule.starts_with('.') {
                name_lower.ends_with(&rule)
            } else if let Some(group) = rule.strip_suffix('*') {
                kind.starts_with(group)
            } else {
                kind == rule
            }
        };
        if !self.accept.is_empty() && !self.accept.iter().any(fits) {
            return Some(format!(
                "{name}: only {} are possible",
                self.accept.join(", ")
            ));
        }
        let max = self.max_bytes.filter(|max| bytes > *max)?;
        Some(format!("{name}: larger than {}", size_text(max)))
    }
}

fn size_text(bytes: u64) -> String {
    let mut size = bytes as f64;
    let mut unit = "bytes";
    for next in ["KB", "MB", "GB"] {
        if size < 1024.0 {
            break;
        }
        size /= 1024.0;
        unit = next;
    }
    format!("{} {unit}", (size * 10.0).round() / 10.0)
}

/// Takes files that are dropped on it, or chosen after a press.
///
/// It refuses the wrong ones by itself and says why. Whatever else is dragged, such as a row or
/// a link, passes to what is around it. With `children` it lies over them only
/// while files are dragged there, for a whole page or list; such a page needs a [`FileButton`]
/// too, since dragging is not possible for everybody.
#[component]
pub fn DropZone(
    /// What to do, for example "Drop images here, or choose them".
    label: String,
    #[props(default)] hint: Option<String>,
    #[props(default)] rules: FileRules,
    on_files: Callback<Vec<FileData>>,
    /// One line high.
    #[props(default)]
    slim: bool,
    #[props(default)] disabled: bool,
    #[props(default)] children: Option<Element>,
) -> Element {
    let wiring = use_wiring(None, disabled, false);
    let disabled = wiring.disabled || wiring.read_only;
    let mut over = use_signal(|| false);
    let mut refused = use_signal(|| None::<String>);
    let take = {
        let rules = rules.clone();
        use_callback(move |files: Vec<FileData>| {
            let (taken, reason) = rules.sort(files);
            refused.set(reason);
            if !taken.is_empty() {
                on_files.call(taken);
            }
        })
    };
    let ondragover = move |event: DragEvent| {
        if !disabled && dom::drags_files(&event) {
            event.prevent_default();
            event.stop_propagation();
            if !*over.peek() {
                over.set(true);
            }
        }
    };
    let ondrop = move |event: DragEvent| {
        if !disabled && dom::drags_files(&event) {
            event.prevent_default();
            event.stop_propagation();
            over.set(false);
            take.call(event.files());
        }
    };
    let reason = rsx! {
        div { class: "dxc-drop-refused", aria_live: "polite",
            if let Some(reason) = refused() {
                IconSlot { icon: Icon(|| rsx! { CircleAlert {} }) }
                span { "{reason}" }
            }
        }
    };
    let text = rsx! {
        IconSlot { icon: Icon(|| rsx! { Upload {} }) }
        span { class: "dxc-drop-label", "{label}" }
        if let Some(hint) = hint { span { class: "dxc-drop-hint", "{hint}" } }
    };
    let over_now = over().then_some("true");
    if let Some(children) = children {
        return rsx! {
            div { class: "dxc-drop-area", ondragover, ondrop,
                {children}
                if over() {
                    // It takes the events of the drag, so that they do not flicker between children.
                    div { class: "dxc-drop-cover", ondragleave: move |_| over.set(false),
                        div { class: "dxc-drop", "data-over": "true", {text} }
                    }
                }
                {reason}
            }
        };
    }
    rsx! {
        div { class: "dxc-drop-box",
            label {
                class: "dxc-drop",
                "data-slim": slim.then_some("true"),
                "data-over": over_now,
                "data-disabled": disabled.then_some("true"),
                ondragover, ondrop,
                ondragleave: move |_| over.set(false),
                {text}
                Files { rules, disabled, id: wiring.id, describedby: wiring.describedby, on_files: take }
            }
            {reason}
        }
    }
}

/// A button that lets the user choose files. Refused files are left out; `on_refuse` gets the
/// reason.
#[component]
pub fn FileButton(
    label: String,
    #[props(default)] rules: FileRules,
    on_files: Callback<Vec<FileData>>,
    #[props(default)] on_refuse: Option<Callback<String>>,
    #[props(default)] look: Look,
    #[props(default)] size: Size,
    #[props(default)] icon: Option<Icon>,
    #[props(default)] disabled: bool,
) -> Element {
    let take = {
        let rules = rules.clone();
        use_callback(move |files: Vec<FileData>| {
            let (taken, reason) = rules.sort(files);
            if let (Some(on_refuse), Some(reason)) = (on_refuse, reason) {
                on_refuse.call(reason);
            }
            if !taken.is_empty() {
                on_files.call(taken);
            }
        })
    };
    rsx! {
        label {
            class: "dxc-button",
            "data-look": look.name(),
            "data-size": size.name(),
            "data-files": "true",
            aria_disabled: disabled.then_some("true"),
            if let Some(icon) = icon { IconSlot { icon } }
            span { class: "dxc-button-label", "{label}" }
            Files { rules, disabled, on_files: take }
        }
    }
}

/// The input of the browser, which has the focus but is not seen.
#[component]
pub(super) fn Files(
    rules: FileRules,
    disabled: bool,
    #[props(default)] id: Option<String>,
    #[props(default)] describedby: Option<String>,
    on_files: Callback<Vec<FileData>>,
) -> Element {
    // Each draw empties it, else the same file could not be chosen twice.
    let mut picks = use_signal(|| 0_u32);
    picks();
    rsx! {
        input {
            class: "dxc-files",
            r#type: "file",
            id,
            aria_describedby: describedby,
            accept: (!rules.accept.is_empty()).then(|| rules.accept.join(",")),
            multiple: rules.multiple,
            disabled,
            value: "",
            onchange: move |event| {
                let files = event.files();
                picks += 1;
                if !files.is_empty() {
                    on_files.call(files);
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_refused_by_ending_type_and_size() {
        let rules = FileRules {
            accept: vec![".csv".into(), "image/*".into(), "text/plain".into()],
            max_bytes: Some(2048),
            multiple: true,
        };
        for (name, kind, bytes, fits) in [
            ("A.CSV", None, 10, true),
            ("a.png", Some("image/png"), 10, true),
            ("notes", Some("text/plain"), 2048, true),
            ("notes", Some("text/plain"), 2049, false),
            ("a.pdf", Some("application/pdf"), 10, false),
            ("csv", None, 10, false),
        ] {
            let refused = rules.refuses(name, kind, bytes);
            assert_eq!(refused.is_none(), fits, "{name} {refused:?}");
        }
        assert_eq!(FileRules::default().refuses("a", None, u64::MAX), None);
    }
}
