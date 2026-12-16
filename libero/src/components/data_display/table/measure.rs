//! A box measured for the pin release's room.

use dioxus::prelude::*;

use crate::hooks::use_element;

/// A hidden box as wide as the leading columns, measured for the room left to pins.
#[component]
pub(super) fn LeadProbe(width: String, lead_px: Signal<f64>) -> Element {
    let probe = use_element();
    let measure = move |event: Event<ResizeData>| {
        let mut lead_px = lead_px;
        if let Ok(size) = event.get_border_box_size()
            && *lead_px.peek() != size.width
        {
            lead_px.set(size.width);
        }
    };
    rsx! {
        div {
            aria_hidden: "true",
            style: "position:absolute;visibility:hidden;pointer-events:none;height:0;width:{width}",
            onmounted: probe.mount(),
            onresize: measure,
        }
    }
}
