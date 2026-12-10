use dioxus::prelude::*;

use crate::context::{HostOutlet, PortalHost};
use crate::hooks::use_portal_slot;

/// Where the menus, selects and tooltips inside it open, for a box of your own that goes
/// fullscreen: on the page while `inside` is false, inside the box while it's true, as nothing
/// outside a fullscreen element shows. Put it inside the box that goes fullscreen, around what
/// opens them. [`Video`](crate::components::Video) does this for its own controls.
///
/// ```rust
/// # use dioxus::prelude::*;
/// # use libero::components::PortalScope;
/// # use libero::hooks::{use_element, use_fullscreen};
/// # fn app() -> Element {
/// let frame = use_element();
/// let full = use_fullscreen(frame);
/// rsx! {
///     div { onmounted: frame.mount(), ..full.attributes(),
///         PortalScope { inside: full.is_fullscreen(),
///             // A `Menu` here opens inside the box in fullscreen.
///         }
///     }
/// }
/// # }
/// ```
#[component]
pub fn PortalScope(
    /// Whether the box is fullscreen: what opens inside shows there, not on the page.
    inside: bool,
    children: Element,
) -> Element {
    let page_portal = use_portal_slot();
    // Owned by the root: the page's outlet outlives this scope.
    let portals =
        use_context_provider(|| PortalHost::new(Signal::new_in_scope(Vec::new(), ScopeId::ROOT)));
    use_drop(move || portals.entries.manually_drop());
    let mut portaled_out = use_hook(|| CopyValue::new(false));
    if *portaled_out.peek() == inside {
        portaled_out.set(!inside);
        page_portal.show((!inside).then(|| rsx! { HostOutlet { host: portals } }));
    }
    rsx! {
        {children}
        if inside {
            HostOutlet { host: portals }
        }
    }
}
