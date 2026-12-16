use dioxus::prelude::*;

/// The portal outlet: a hitless viewport box; [`PortalEntry`] takes the hits.
const PORTAL_ROOT_STYLE: &str = "position:fixed;inset:0;pointer-events:none;";

#[component]
pub(in crate::platform::backend) fn PortalRoot(children: Element) -> Element {
    rsx! {
        div { style: PORTAL_ROOT_STYLE, {children} }
    }
}

/// One portaled entry, taking hits again below [`PORTAL_ROOT_STYLE`].
#[component]
pub(in crate::platform::backend) fn PortalEntry(children: Element) -> Element {
    rsx! {
        div { display: "contents", pointer_events: "auto", {children} }
    }
}
