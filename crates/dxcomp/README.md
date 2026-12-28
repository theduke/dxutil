# dxcomp

Styled Dioxus components: buttons and inputs, dialogs and menus, layout controls,
date and color pickers, and virtual lists.

## Use

```toml
[dependencies]
dioxus = { version = "0.7.9", features = ["web"] }
dxcomp = { git = "https://github.com/theduke/dxutil", features = ["web"] }
```

Render `Stylesheet` once near your app root:

```rust
use dioxus::prelude::*;
use dxcomp::button::{Button, ButtonVariant};

fn App() -> Element {
    let mut count = use_signal(|| 0);
    rsx! {
        dxcomp::Stylesheet {}
        Button {
            variant: ButtonVariant::Outline,
            onclick: move |_| count += 1,
            "Clicked {count} times"
        }
    }
}
```

Components are grouped in modules such as `button`, `dialog`, `combobox`, and
`virtual_list`. Lower-level primitives are available through `dxcomp::primitives`.

## Styling and interaction

The theme follows `prefers-color-scheme`. Set `data-theme="light"` or
`data-theme="dark"` on the HTML element to override it. Customize shared `--dx-*`
and component CSS variables in your app stylesheet. `dxcomp::CSS` exposes the
stylesheet for applications that manage style injection themselves.

Popups, sidebar hooks, and virtual lists require a DOM-capable renderer with
Dioxus JavaScript evaluation support. Static rendering produces markup without
those interactions.

Give `VirtualList` a scrolling container with a bounded height. For imperative
scrolling, call `use_virtual_list_scroller()` in an ancestor component, then call
`scroll_to(index)` on its returned handle. The hook provides the handle to
descendant lists through Dioxus context.

## Core parts

`dxcomp::parts` holds the successors of the first components: `Button`, `IconButton`,
`Badge`, `Count` and `Segmented`. They share the enums `Look`, `Size`, `Tone` and `Hue`,
take explicit callbacks and slots, and have no `class` or `style`. Render `parts::Styles`
once, next to `Stylesheet` if you still use the components at the crate root.

```rust
use dioxus::prelude::*;
use dioxus_icons::lucide::Plus;
use dxcomp::parts::{Button, Icon, Look, Segment, Segmented};

fn Toolbar() -> Element {
    let mut display = use_signal(|| "list");
    rsx! {
        Segmented {
            label: "Display", value: display(),
            options: vec![Segment::new("list", "List"), Segment::new("board", "Board").count(3)],
            on_change: move |next| display.set(next),
        }
        Button { look: Look::Primary, icon: Icon(|| rsx! { Plus {} }), "New task" }
    }
}
```

A button with `to` is a link: `onclick` runs first, also with a modifier key, and may call
`prevent_default`. While `pending`, a button keeps its width and the focus and ignores
clicks. With `disabled` and a `reason` it stays reachable by keyboard.

### Overlays

`Popover`, `MenuButton`, `ContextMenu`, `Menu` and `Tooltip` are written where they belong and
are never clipped there. Escape closes the innermost one, and the focus returns. Below 760 px
they are sheets at the bottom, except tooltips and those with `keep_selection`.

```rust
use dioxus::prelude::*;
use dxcomp::parts::{MenuAction, MenuButton, MenuItem};

fn NoteMenu() -> Element {
    let mut pinned = use_signal(|| false);
    let items = use_callback(move |()| -> Vec<MenuItem> {
        let toggle = Callback::new(move |()| pinned.toggle());
        vec![
            MenuAction::new("Pinned", toggle).checked(pinned()).keep_open().into(),
            MenuAction::new("Delete", Callback::new(|()| {})).danger().into(),
        ]
    });
    rsx! { MenuButton { label: "Note", items, "Note" } }
}
```

`Floating` is the surface under them, for one with a content of its own; `place` is only the
arithmetic. Its `focus` says whether it takes the focus: a card that the pointer has opened takes
it only for a press, so that its text can be marked. With `keep_selection` (there
`FocusUse::Keep`) an overlay leaves focus, caret and marked text alone: an
editor opens a `Menu` at `Anchor::Caret` and gives its keys to `MenuKeys::handle`.

In the browser overlays are in the top layer. Other renderers use fixed elements, so there an
element around an overlay must not have `transform`, `filter` or `contain: layout`, and
`Anchor::Caret` is at the bottom of the window.

### Dialogs, sheets and messages

```rust
use dioxus::prelude::*;
use dxcomp::parts::{Button, Dialog, Look, Toast, ToastProvider, use_toasts};

fn App() -> Element {
    rsx! { ToastProvider { Rename {} } }
}

#[component]
fn Rename() -> Element {
    let mut open = use_signal(|| false);
    let toasts = use_toasts();
    rsx! {
        Button { onclick: move |_| open.set(true), "Rename" }
        Dialog {
            open, title: "Rename", on_close: move |()| open.set(false),
            footer: rsx! {
                Button {
                    look: Look::Primary,
                    onclick: move |_| {
                        open.set(false);
                        toasts.show(Toast::done("Renamed").action("Undo", || {}));
                    },
                    "Rename"
                }
            },
            input { autofocus: true, aria_label: "Name" }
        }
    }
}
```

`Dialog`, `AlertDialog` and `Sheet` are shown while `open` is set, and `on_close` only asks:
the owner may keep them open. A `Sheet` with `SheetLimit::Half` and without `modal` leaves the
page usable and tells with `on_free_height` how much of it stays visible. The browser disables
everything outside of a modal dialog, so an open one also shows the messages. `FinderDialog` is
one with a field and what it finds, without a title; on a phone it fills the window.

`dom::dismiss_top` closes the innermost overlay, for the back button of a device, and
`dom::use_dismiss` gives something else a place in that order.

`SplitPane` puts a divider between two areas. Its `size` is a signal that only the box around
the pane reads, so moving the divider does not draw the content again. For a layout of your
own, such as three panes in a row, put a `SplitDivider` between two elements: it measures them
and tells where the user moves it.

### Tokens

All rules are in the cascade layers `dx.reset` and `dx.components`; unlayered application
rules for bare elements (`button { … }`) win over them, so leave out classes that start with
`dxc-` there. `parts::TOKENS` has neutral values. An application with a theme of its own
renders only `parts::CSS` and defines these names:

| Tokens | Use |
| --- | --- |
| `--dx-surface`, `-side`, `-raised`, `-pop`; `--dx-fill`, `-active` | grounds; hover and active |
| `--dx-border`, `-strong`, `-control` | hairline, outline, edge of a control |
| `--dx-text`, `-muted`, `-subtle` | text |
| `--dx-accent`, `-text`, `-soft`; `--dx-on-accent` | selection, focus, main action |
| `--dx-ok`, `--dx-warn`, `--dx-bad`, each with `-text`, `-soft`; `--dx-on-…` | status |
| `--dx-hue-<name>`, `-text`, `-soft` | categories, see `Hue` |
| `--dx-pill` | 1: a coloured ground, 0: a dot |
| `--dx-font`; `--dx-type-micro`, `-caption`, `-ui` | family; size and line height |
| `--dx-radius-tag`, `-control`, `-menu`, `-sheet`; `--dx-height-small`, `-default`, `-field`; `--dx-touch` | geometry |
| `--dx-shadow-1`, `-3`; `--dx-scrim`; `--dx-fast` | elevation of a card, of an overlay; ground behind a sheet; transition |

Set `color-scheme` with the mode, since some rules use `light-dark()`. If both style sheets
are mounted, `Stylesheet` defines `--dx-accent` with another meaning on `:root`: put the parts
in an element with the class `parts::THEME_SCOPE`, or define the token yourself.

`dxcomp::dom` has the handle `NodeRef` to focus, measure or reveal an element without script.

### Fields

```rust
use dioxus::prelude::*;
use dxcomp::parts::{Field, Input, NumberInput};

#[component]
fn Limits() -> Element {
    let mut name = use_signal(String::new);
    let mut size = use_signal(|| Some(20.0));
    let error = name().is_empty().then(|| "Give it a name.".to_string());
    rsx! {
        Field { label: "Name", hint: "Everyone sees it.", required: true, error,
            Input { value: name(), on_input: move |text| name.set(text) }
        }
        Field { label: "Largest file",
            NumberInput { value: size(), on_change: move |next| size.set(next), min: 1.0, max: 500.0, unit: "MB" }
        }
    }
}
```

- A `Field` has one control and wires label, hint and error to it. Outside of a `Field` give the
  control a `label`.
- **What is typed is never written back.** Dioxus writes the `value` of an `input` with each draw.
  Where the renderer is apart from the page (desktop, Android) that comes late and undoes the
  letters typed since. The fields here only write a value that comes from elsewhere. A plain
  `input { value, oninput }` still loses letters there, so use these. To refuse a letter, set
  another value than the one typed; leaving the value as it is does not take the letter back.
- `Input` has `kind` for the keyboard of a touch device, for search, for code and for the name of
  an account. A form for sign-in gives its fields a `name` and `Size::Large`. `PasswordInput`
  and `TextArea { secret: true }` hide their text; `Autofill::Off` keeps password managers away.
- `NumberInput` tells each allowed number while it is typed, and moves a number into the range
  when the user leaves. `Stepper` is one with two buttons. `TimeInput` uses the browser's.
- `Checkbox`, `Switch` and `RadioGroup` show what the value says, so an owner may refuse or take
  time (`pending`).
- `Slider`: `on_input` while it moves, `on_change` at the end; `buffered`, `bubble`, `text`,
  vertical, and tracks with colours.
- `Tabs` belong to the `TabPanel` with the same `id`. `TabLook::Icons` names only the open one.
- `DropZone` and `FileButton` check `FileRules` also for dropped files. `ColorField`, `Pager` and
  `Progress` complete the set.
- On desktop and Android an overlay gives the focus back to the part that had it. An element of
  your own takes part with `NodeRef::note_focus` in `onfocus` and `note_blur` in `onblur`.

### Choosing and dates

`Select` is for some fixed choices, `Combobox` for many or for those of a server, `MultiSelect`
shows several as chips, and `SuggestInput` proposes text without insisting. All of them draw
`PickList`, which also works alone in a `Popover` or as `MenuItem::Custom`. Options are
`PickOption::new(value, label)` with `detail`, `icon`, `hue`, `end`, `group`, `section`, `words`
and `blocked(reason)`.

- Without `on_search` the list searches by itself, best match first. With it the owner gets the
  text 150 ms after the last letter and hands in all `options` that fit, with `loading`, `error`
  and `on_retry`. `on_open` is the moment to load the first ones.
- `on_create` adds a row that makes something new out of the text; `sections` are a rail beside
  the rows that the Tab key goes through; `lead` draws a picture in place of the icon.
- Rows are drawn in pieces of 100, so thousands of options are fine.

`DatePicker` and `DateTimePicker` are typed in the notation of the device and open a `Calendar`
with the button or Alt and the down key. dxcomp does not know the zone of the user: pass `today`,
and `zone` as text. `HoverCard` shows a preview after a rest of the pointer.

## Features

No features are enabled by default. Choose the feature matching your renderer:

| Feature | Enables |
| --- | --- |
| `dxform` | Typed field, select, toggle, submit, and reset bindings to dxform |
| `web` | Dioxus web renderer and web primitives |
| `desktop` | Dioxus desktop renderer |
| `fullstack` | Fullstack support |
| `server` | Server and fullstack support |
| `native` | Dioxus native renderer |

## Form fields

`dxcomp::form` is always available. `Field`, `FieldLabel`, `FieldDescription`,
`FieldErrorList`, `TextInput`, `form::Textarea`, `PasswordInput`, and `SubmitButton` work with application-owned
signals and do not require dxform. Render `Stylesheet` once for their styles.

```rust
use dioxus::prelude::*;
use dxcomp::form::*;

fn PasswordField() -> Element {
    let mut password = use_signal(String::new);
    rsx! {
        Field { id: "login-password", label: "Password", description: "Use your account password.",
            PasswordInput {
                value: password(),
                oninput: move |event: FormEvent| password.set(event.value()),
                autocomplete: "current-password",
            }
        }
        SubmitButton { pending: false, pending_label: "Signing in…", "Sign in" }
    }
}
```

`Field` stacks label, control, description, and errors. Set `layout:
FieldLayout::Inline` for checkbox or switch rows. For a rich label, omit `label`,
set `labelling: FieldLabelling::Native`, and render `FieldLabel` in children.
`FieldErrorList` remains mounted as a polite live region even when empty.
`SubmitButton` uses the existing `Spinner` while pending, disables itself, and
sets `aria-busy`. Its spinner is decorative; keep any application status
announcement in a separate live region. Password visibility is uncontrolled by
default; `visible` and `on_visible_change` support controlled visibility.

### Manual text controls and actions

`form::TextInput` and `form::Textarea` accept `value: String` and an `oninput`
handler. They consume the nearest `Field` context to apply control IDs, labels,
descriptions, visible errors, and native disabled/required/read-only flags.
They preserve your draft and do not parse or validate it. Input/change callbacks
are suppressed while disabled or read-only. Native renderer focus/blur support
has the same limitations as the bound controls below. The existing root `Input`
and `Textarea` APIs remain unchanged and do not automatically consume context.

Dioxus 0.7 exposes `spellcheck` through both its global and input attribute
extensions. On component wrappers (including the original `Input`), use the
quoted attribute syntax `"spellcheck": "false"` to avoid ambiguous builder
methods. This still forwards the normal HTML attribute to the native control.

```rust
use dioxus::prelude::*;
use dxcomp::{ActionButton, CopyButton, CopyRequest, form};

#[component]
fn Note(on_copy: EventHandler<CopyRequest>) -> Element {
    let mut title = use_signal(String::new);
    rsx! {
        form::Field { id: "note-title", label: "Title", description: "A descriptive title.",
            form::TextInput { value: title(), oninput: move |event: FormEvent| title.set(event.value()) }
        }
        ActionButton { pending: false, pending_label: "Saving…", "Save" }
        CopyButton { value: title(), label: "Copy title", show_label: true, on_copy }
    }
}
```

`ActionButton` shares pending presentation with `form::SubmitButton` but defaults
to `type="button"`. Both take application-owned pending state and disable while
pending; they do not start or cancel operations. Explicit HTML button attributes
can select a different button type. Their spinner is decorative.

`CopyButton` always uses `type="button"`. Its injected `on_copy` receives a
`CopyRequest`: read `value()` and eventually call `complete(Result<(), String>)`.
There is no clipboard JS or platform dependency. Pending copies cannot be
started twice. Changing the value clears feedback and invalidates older results,
including when the value changes away and back. A retained request from the
button is ignored after unmount. Success and progress use a polite live region;
failure also displays a concise manual-copy hint. Keep the source text selectable
beside the button for that fallback. Platform error details are not displayed.
Extended attributes, including class, apply to the button.

### Typed dxform binding

Enable `dxcomp`'s `dxform` feature and add `dxform` as a direct dependency:

```toml
dxcomp = { git = "https://github.com/theduke/dxutil", features = ["web", "dxform"] }
dxform = { git = "https://github.com/theduke/dxutil" }
```

```rust
use dioxus::prelude::*;
use dxcomp::form::*;
use dxform::prelude::*;
use dxform::FieldValidationContext;

#[derive(Clone, Default, PartialEq)]
enum Plan { #[default] Free, Team }

#[derive(Clone, Default, PartialEq)]
struct Signup {
    name: String,
    age: Option<u32>,
    password: String,
    newsletter: bool,
    plan: Plan,
}

fn SignupForm() -> Element {
    let form = use_form_with_options(|| {
        FormOptions::new(Signup::default())
            .validation(ValidationStrategy::blur())
            .on_submit(SubmitHandler::sync(|_ctx: SubmitContext<Signup>| Ok(())))
    });
    let scope = form.scope();
    let name = scope.field(
        FieldSpec::new("name", |s: &Signup| s.name.clone(), |s, v| s.name = v)
            .validator(FieldValidator::sync(|ctx: FieldValidationContext<Signup, String>| {
                if ctx.value.trim().is_empty() {
                    vec![FormError::field(ctx.path, "Enter your name.")]
                } else {
                    vec![]
                }
            })),
    );
    let age = scope.field(
        FieldSpec::new("age", |s: &Signup| s.age, |s, v| s.age = v).input_draft(),
    );
    let password = scope.field(FieldSpec::new(
        "password", |s: &Signup| s.password.clone(), |s, v| s.password = v,
    ));
    let newsletter = scope.field(FieldSpec::new(
        "newsletter", |s: &Signup| s.newsletter, |s, v| s.newsletter = v,
    ));
    let plan = scope.field(FieldSpec::new(
        "plan", |s: &Signup| s.plan.clone(), |s, v| s.plan = v,
    ));
    rsx! {
        form { novalidate: true, onsubmit: form.submit_handler(),
            FormErrors { form: form.clone() }
            FormField { field: name.clone(), id: "signup-name", label: "Name", required: true,
                FieldInput { field: name, autocomplete: "name" }
            }
            FormField { field: age.clone(), id: "signup-age", label: "Age", description: "Optional.",
                FieldInput { field: age, r#type: "text", inputmode: "numeric" }
            }
            FormField { field: password.clone(), id: "signup-password", label: "Password",
                FieldPasswordInput { field: password, autocomplete: "new-password" }
            }
            FormField { field: newsletter.clone(), id: "signup-newsletter", label: "Send updates", layout: FieldLayout::Inline,
                FieldCheckbox { field: newsletter }
            }
            FormField { field: plan.clone(), id: "signup-plan", label: "Plan",
                FieldNativeSelect { field: plan, options: vec![
                    SelectChoice::new(Plan::Free, "Free"),
                    SelectChoice::new(Plan::Team, "Team"),
                ] }
            }
            FormSubmitButton { form: form.clone(), pending_label: "Saving…", "Create account" }
            FormResetButton { form, disabled_when_clean: true, "Reset" }
        }
    }
}
```

`FieldInput<V, R>`, `FieldTextarea<V, R>`, and `FieldPasswordInput<V, R>` accept
`FieldHandle<V, R, String>`: `V` can be any cloneable, comparable application
value. They display `draft()` even if parsing fails, and default `name` to the
field path. Bindings own `value` / `checked`; extended attributes cannot override
them. Native `type="number"` can sanitize partial input to an empty string;
use `type="text"` with `inputmode="decimal"` or `"numeric"` to preserve it.
Caller input/focus/blur handlers run after binding. `onchange` on text controls
is forwarded only. `FieldTextarea` also accepts `TextareaVariant`.

`FieldCheckbox`, `FieldSwitch`, and `FieldNativeCheckbox` bind typed bool values.
The styled controls use labelable primitive buttons. `FieldNativeSelect` maps
option indexes to typed values without serializing them; an unmatched value
shows a disabled placeholder. `FieldSelect` accepts `SelectOption::<T>` children
and applies IDs and ARIA to its trigger button. Set `text_value` on options with
non-string values so the trigger label and typeahead have display text.
For optional choices use
`T = Option<X>` with an explicit `None` option. Read-only value controls ignore
changes; text controls also receive native `readonly`.

### Application types and string drafts

`text_draft` avoids trait implementations on foreign types:

```rust
use dxform::prelude::*;

#[derive(Clone, Default, PartialEq)]
enum AppValue { #[default] Null, Int(i64) }

fn integer_field(scope: &FormScope<AppValue, AppValue>) -> FieldHandle<AppValue, AppValue, String> {
    scope.field(
        FieldSpec::new("value", |v: &AppValue| v.clone(), |v, next| *v = next)
            .text_draft(
                |v| match v { AppValue::Null => String::new(), AppValue::Int(n) => n.to_string() },
                |text| {
                    let text = text.trim();
                    if text.is_empty() {
                        Ok(AppValue::Null)
                    } else {
                        text.parse::<i64>().map(AppValue::Int)
                            .map_err(|error| FormError::new(format!("invalid number: {error}")))
                    }
                },
            ),
    )
}
```

Use the same handle with `FormField` and `FieldInput`; no dxcomp trait is needed.
`FieldSpec::new` requires `Default`. If the foreign type lacks it, construct the
public `FieldSpec { .. }` with its format, parse, and emptiness closures, then use
`text_draft`. `set_draft` assigns parse error sources automatically.

### Custom layouts and accessible editors

`FieldProvider` adds no element, so table rows and plugin editors can share the
same IDs and errors without a wrapper div:

```rust
use dioxus::prelude::*;
use dxcomp::form::*;
use dxform::prelude::*;

#[component]
fn NumberRow(field: FieldHandle<u32, u32, String>) -> Element {
    let ids = FieldIds::from_path("settings-form", field.path().as_str());
    let base = FieldState {
        labelling: FieldLabelling::LabelledBy,
        has_description: true,
        ..FieldState::new(ids.clone())
    };
    let (state, _) = bound_field_state(&field, base, ErrorVisibility::Auto);
    rsx! {
        FieldProvider { state,
            tr {
                th { id: ids.label, scope: "row", "Count" }
                td {
                    FieldInput { field: field.clone(), inputmode: "numeric" }
                    FieldDescription { "Number of entries." }
                    FieldErrors { field }
                }
            }
        }
    }
}

#[component]
fn CustomEditor(#[props(extends = GlobalAttributes)] attributes: Vec<Attribute>) -> Element {
    let (control, rest) = use_field_control(attributes);
    rsx! { div { role: "textbox", tabindex: "0", ..control.aria_attributes(), ..rest } }
}
```

Custom editors must implement their own editing, keyboard behavior, and native
interaction flags. `aria_attributes()` sets IDs and ARIA only. With a rich custom
description or errors, set `FieldState.has_description` / `has_errors` to match
what is rendered. Render errors at `ids.errors` using the same visibility policy.

| Attribute | Resolution |
| --- | --- |
| `id` | Caller attribute, context control ID, then per-instance fallback |
| `aria-labelledby` | Caller replaces; otherwise context label for `LabelledBy` |
| `aria-describedby` | Context description and visible errors, then caller IDs; deduplicated |
| `aria-invalid` | Caller explicit value wins; otherwise visible errors |
| disabled, required, read-only | Caller flags OR context flags |

Set IDs on `Field` / `FormField`. A control-level ID overrides context and can
break its label's `for`. Generated IDs are unique per component, including
repeated fields, but use a process-wide counter and are **not hydration-safe**.
Supply explicit IDs or `FieldIds::from_path(form_unique_prefix, field_path)` when
hydrating. Use a different prefix for each form instance; use stable list keys
when reordering items. `merge_idrefs` is also available for app-owned markup.

### Validation and actions

`ErrorVisibility::Auto` shows parse/validation errors once touched and either
unfocused, after a submit attempt, or validating on change. Other policies are
`Touched`, `AfterSubmit`, `Always`, and `Never`. Submit errors always appear unless
`Never`. Touched includes typing before blur. `FormErrors` shows root/form errors
after submit, plus submit errors immediately; `include_field_errors` includes all
paths. Supply `format_error: Callback<FormError, String>` to localize messages.

Bindings call `handle_draft_change`, `handle_value_change`, `handle_focus`, and
`handle_blur`. Field and form validation strategies are unioned. Existing setters
and `on_blur()` / `on_focus()` do not validate. Blur/change validation skips a field
while it has parse errors. Set `novalidate` on forms with native `required`
attributes to let dxform own the messages. `disable_while_submitting` on a
`FormField` is opt-in. `FormSubmitButton` derives pending from form metadata;
`FormResetButton` resets drafts and clears parse errors. Reset retains dxform's
`submit_attempted` flag.

Async validation results are not epoch-guarded: overlapping runs may apply stale
results, including after changes or reset. Prefer synchronous on-change validators
and avoid overlapping async validation; use explicit/submit validation where that
fits the application. Mount strategy is reported but not automatically run.
`FieldMeta.errors` is node-local; render leaf `FieldErrors` or gather `FormMeta`
errors when a custom editor contains descendant fields. Legacy
`dxform::on_input_text` drops invalid text; prefer drafts for parsing controls.

### Renderer support

| Capability | Browser | Desktop webview | Native / Blitz |
| --- | --- | --- | --- |
| Shell, IDs, labels, errors | Yes | Yes | Markup; AT depends on Blitz accessibility |
| Text / textarea drafts | Yes | Yes | Input events work |
| Focus / blur and blur validation | Yes | Yes | No focus events; input marks touched, blur validation never runs |
| Native checkbox | Yes | Yes | Input events work |
| Styled checkbox / switch | Yes | Yes | Click toggling expected; programmatic focus is a no-op, unverified |
| Native select | Yes | Yes | No select widget |
| Styled select | Yes | Yes | Unsupported; floating eval is a no-op |
| Form submit event | Yes | Yes | No Dioxus submit event |
| Password visibility | Yes | Yes | Unverified |

For Native or an action outside a form, use `FormSubmitButton { submit_on_click:
true, .. }`. It uses `type="button"` and directly calls `submit()`; do not combine
it with another submitting form handler. On Native, `Auto` visibility behaves
like `Touched` because fields never receive focus events. Basic form controls
add no JavaScript; styled select inherits the existing floating positioning JS.

## Development

See [workspace setup](../../README.md#development). Run crate tests from the root:

```sh
cargo test -p dxcomp --locked --quiet --message-format=short
```
