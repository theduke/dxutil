use dioxus::prelude::*;

macro_rules! names {
    ($type:ident { $($variant:ident => $name:literal),+ $(,)? }) => {
        impl $type {
            /// The value of the data attribute that the styles select.
            pub const fn name(self) -> &'static str {
                match self { $(Self::$variant => $name),+ }
            }
        }
    };
}

/// Meaning of a status. Categories without a meaning use a [`Hue`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Neutral,
    Accent,
    Ok,
    Warning,
    Danger,
}
names!(Tone {
    Neutral => "neutral", Accent => "accent", Ok => "ok", Warning => "warn", Danger => "bad",
});

/// Colour of a category, such as a type or a label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hue {
    Slate,
    Red,
    Orange,
    Amber,
    Green,
    Teal,
    Blue,
    Indigo,
    Purple,
    Pink,
}
names!(Hue {
    Slate => "slate", Red => "red", Orange => "orange", Amber => "amber", Green => "green",
    Teal => "teal", Blue => "blue", Indigo => "indigo", Purple => "purple", Pink => "pink",
});

impl Hue {
    pub const ALL: [Self; 10] = [
        Self::Slate,
        Self::Red,
        Self::Orange,
        Self::Amber,
        Self::Green,
        Self::Teal,
        Self::Blue,
        Self::Indigo,
        Self::Purple,
        Self::Pink,
    ];
}

/// Height of a control. A touch device gets a target of 44 px in each case.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    /// 26 px, inside rows and toolbars of a pane.
    Small,
    /// 32 px.
    #[default]
    Default,
    /// 36 px, next to a query field.
    Field,
    /// 44 px with larger text, for the one form of a page, such as sign-in.
    Large,
}
names!(Size { Small => "small", Default => "default", Field => "field", Large => "large" });

/// How much an action stands out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    /// The one main action of a view.
    Primary,
    #[default]
    Outline,
    /// No ground until the pointer is over it.
    Ghost,
    /// A tinted ground, for an action that belongs to the content around it.
    Soft,
    /// Confirms something that cannot be taken back.
    Danger,
    /// Leads to such an action.
    DangerGhost,
}
names!(Look {
    Primary => "primary", Outline => "outline", Ghost => "ghost", Soft => "soft",
    Danger => "danger", DangerGhost => "danger-ghost",
});

/// Draws an icon when the part that holds it is drawn: `Icon(|| rsx! { Plus {} })`.
///
/// The part sets the size and the strength of the lines, and hides the icon from assistive
/// technology.
#[derive(Clone, Copy, Debug)]
pub struct Icon(pub fn() -> Element);

impl PartialEq for Icon {
    fn eq(&self, other: &Self) -> bool {
        // At worst two copies of one function count as different, which draws once more.
        std::ptr::fn_addr_eq(self.0, other.0)
    }
}

/// The slot that every part uses for an [`Icon`]: 16 px, unless the styles around it say more.
#[component]
pub fn IconSlot(icon: Icon) -> Element {
    rsx! {
        span { class: "dxc-icon", aria_hidden: "true", {(icon.0)()} }
    }
}
