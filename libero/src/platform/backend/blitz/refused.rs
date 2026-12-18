//! Presses and Tab stops the web refuses and Blitz does not (734): a disabled
//! control takes no click, an `inert` subtree neither a click nor focus.

use std::cell::Cell;

use blitz_dom::{BaseDocument, local_name};
use blitz_traits::events::{BlitzScrollEvent, DomEvent, DomEventData, EventDispatchSource};
use dioxus::prelude::*;
use dioxus_native_dom::{NodeHandle, NodeId};

use super::FreeDoc;
use super::{
    BLANK_PRESS, activate, ancestors, anchor, defer, doc, focus, focusable_ancestor, forget_press,
    is_rendered, resolved_style_value, swallow, wheel,
};

thread_local! {
    /// The last press's client point. See [`release`].
    static PRESSED_AT: Cell<Option<(f64, f64)>> = const { Cell::new(None) };
    /// Whether it was a finger's, on a box that takes no pan. See [`swiped`].
    static UNPANNED: Cell<bool> = const { Cell::new(false) };
    /// Whether the app cancelled the press's `mousedown`: focus stays where it is.
    static KEPT: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn pressed(event: &Event<PointerData>) {
    KEPT.set(false);
    let point = event.client_coordinates();
    PRESSED_AT.set(Some((point.x, point.y)));
    UNPANNED.set(event.pointer_type() == "touch" && unpanned(point.x, point.y).unwrap_or(false));
}

/// Whether `touch-action: none` holds at a client point, up to the nearest scroller.
fn unpanned(x: f64, y: f64) -> Option<bool> {
    let anchor = anchor()?;
    let doc = anchor.free_doc()?;
    let hit = doc.hit(x as f32, y as f32)?;
    let scrolls = |id| {
        [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)]
            .iter()
            .any(|&(dx, dy)| wheel::can_scroll(&doc, id, dx, dy))
    };
    for id in ancestors(&doc, hit.node_id) {
        if resolved_style_value(&doc, id, "touch-action") == "none" {
            return Some(true);
        }
        if scrolls(id) {
            break;
        }
    }
    Some(false)
}

/// A finger that moved where Blitz pans nothing still clicks and moves focus on its release;
/// the web's does neither.
pub(super) fn swiped(event: &Event<PointerData>) {
    let point = event.client_coordinates();
    let moved = PRESSED_AT
        .get()
        .is_some_and(|(x, y)| (point.x - x).abs() > 2.0 || (point.y - y).abs() > 2.0);
    if UNPANNED.take() && moved {
        event.prevent_default();
        forget_press();
        BLANK_PRESS.set(false);
    }
}

pub(super) fn is_inert(doc: &BaseDocument, node_id: NodeId) -> bool {
    ancestors(doc, node_id).any(|id| {
        doc.get_node(id)
            .and_then(|node| node.element_data())
            .is_some_and(|element| element.attr(local_name!("inert")).is_some())
    })
}

/// A Tab stop the web skips and Blitz does not: under `inert`, or not rendered.
pub(super) fn refuses_tab(doc: &BaseDocument, node_id: NodeId) -> bool {
    is_inert(doc, node_id) || !is_rendered(doc, node_id)
}

fn refuses_press(doc: &BaseDocument, node_id: NodeId) -> bool {
    doc.get_node(node_id)
        .and_then(|node| node.element_data())
        .is_some_and(|element| {
            let control = [
                local_name!("button"),
                local_name!("input"),
                local_name!("select"),
                local_name!("textarea"),
            ]
            .contains(&element.name.local);
            element.attr(local_name!("inert")).is_some()
                || (control && element.attr(local_name!("disabled")).is_some())
        })
}

/// The outermost node from `node_id` up that refuses a press.
fn refusing(doc: &BaseDocument, node_id: NodeId) -> Option<NodeId> {
    ancestors(doc, node_id)
        .filter(|&id| refuses_press(doc, id))
        .last()
}

/// Where a press on `node_id` counts from: outside a disabled control or an
/// `inert` subtree holding it.
pub(super) fn press_origin(doc: &BaseDocument, node_id: NodeId) -> Option<NodeId> {
    match refusing(doc, node_id) {
        Some(outer) => doc.get_node(outer)?.parent,
        None => Some(node_id),
    }
}

/// Keeps Blitz from focusing what a refused or [`swallow`]ed press hit: it moves focus on the press.
pub(super) fn mouse_pressed(event: &Event<MouseData>) {
    KEPT.set(!event.default_action_enabled());
    let refused = || {
        let anchor = anchor()?;
        let doc = anchor.free_doc()?;
        let point = event.client_coordinates();
        let hit = doc.hit(point.x as f32, point.y as f32)?;
        refusing(&doc, hit.node_id)
    };
    if swallow::pending() || refused().is_some() {
        event.prevent_default();
    }
}

/// Queues a `scrollend` on the wrapper, ahead of the click Blitz queues once this release is
/// handled: a mouse's click comes after a prevented release too. See [`drop_click`].
fn refuse_click(anchor: &NodeHandle, wrapper: NodeId) {
    let mut doc = anchor.doc_mut();
    let now = doc.frame_time();
    let data = BlitzScrollEvent {
        scroll_top: 0.0,
        scroll_left: 0.0,
        scroll_width: 0,
        scroll_height: 0,
        client_width: 0,
        client_height: 0,
    };
    doc.queue_event(DomEvent::new(
        wrapper,
        DomEventData::ScrollEnd(data),
        EventDispatchSource::Script,
        now,
    ));
}

/// The wrapper's `scrollend`, which only [`refuse_click`] sends: takes the waiting click back.
pub(super) fn drop_click() {
    let Some(anchor) = anchor() else {
        return;
    };
    let mut doc = anchor.doc_mut();
    let mut kept = Vec::new();
    while let Some(event) = doc.pop_pending_event() {
        if !matches!(
            event.data,
            DomEventData::Click(_) | DomEventData::ContextMenu(_)
        ) {
            kept.push(event);
        }
    }
    for event in kept {
        doc.queue_event(event);
    }
}

/// Refuses the click of a release on a disabled control or under `inert`, or one whose click is
/// [`swallow`]ed, within 2px of the press only.
pub(super) fn release(event: &Event<PointerData>) {
    let swallowed = swallow::take();
    let point = event.client_coordinates();
    let still = PRESSED_AT
        .take()
        .is_some_and(|(x, y)| (point.x - x).abs() <= 2.0 && (point.y - y).abs() <= 2.0);
    let Some(anchor) = anchor().filter(|_| still) else {
        return;
    };
    let wrapper = doc().and_then(|doc| doc.wrapper_id());
    let (before, target) = {
        let Some(doc) = anchor.free_doc() else {
            return;
        };
        let Some(hit) = doc.hit(point.x as f32, point.y as f32) else {
            return;
        };
        if !swallowed && refusing(&doc, hit.node_id).is_none() {
            return;
        }
        let target =
            focusable_ancestor(&doc, hit.node_id).filter(|&target| Some(target) != wrapper);
        (doc.get_focussed_node_id(), target)
    };
    event.prevent_default();
    if let Some(wrapper) = wrapper {
        refuse_click(&anchor, wrapper);
    }
    forget_press();
    BLANK_PRESS.set(false);
    // A press that cancelled its `mousedown` keeps focus where it is, as does a swallowed one
    // (a scrim's press on the web and WebView, 4907, 4915).
    if swallowed || KEPT.take() {
        return;
    }
    match (target, wrapper) {
        (Some(target), _) => activate::focus_pressed(before, target),
        // The web's press on nothing focusable: focus leaves for `<body>`.
        (None, Some(wrapper)) => defer(&anchor, move |doc| {
            if doc.get_focussed_node_id() == before && before != Some(wrapper) {
                focus::watch(doc);
                doc.set_focus_to(wrapper);
            }
        }),
        (None, None) => {}
    }
}

/// Tab or Shift+Tab whose next stop Blitz would find under `inert` or not rendered
/// (`visibility: hidden`, `display: none`): prevented, and focus goes to the next one outside it.
pub(super) fn tab(event: &Event<KeyboardData>) {
    if event.key() != Key::Named(NamedKey::Tab) || !event.default_action_enabled() {
        return;
    }
    let Some(anchor) = anchor() else {
        return;
    };
    let back = event.modifiers().shift();
    let next = {
        let Some(doc) = anchor.free_doc() else {
            return;
        };
        let Some(start) = doc.get_focussed_node_id().and_then(|id| doc.get_node(id)) else {
            return;
        };
        let step = |filter: &dyn Fn(NodeId) -> bool| {
            let filter = |node: &blitz_dom::Node| node.is_focussable() && filter(node.id);
            if back {
                doc.prev_node(start, filter)
            } else {
                doc.next_node(start, filter)
            }
        };
        let refused = |id| refuses_tab(&doc, id);
        let blitz = step(&|_| true);
        if !blitz.is_some_and(refused) {
            return;
        }
        step(&|id| !refused(id))
    };
    event.prevent_default();
    let Some(next) = next else {
        return;
    };
    let mut doc = anchor.doc_mut();
    focus::watch(&doc);
    doc.set_focus_to(next);
}
