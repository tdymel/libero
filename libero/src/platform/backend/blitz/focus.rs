//! Focus moves by libero's `focus()` and `blur()` and by Tab, each checked at [`Outlet`]'s
//! next flush: Blitz's own events miss `:focus-visible` and run before the reveal.
//!
//! [`Outlet`]: super::Outlet

use std::cell::Cell;

use blitz_dom::BaseDocument;
use dioxus::prelude::*;
use dioxus_native_dom::NodeId;

use super::FreeDoc;
use super::{BlitzElement, Doc, ancestors, anchor, defer, doc, flush_soon, reveal};
use crate::platform::ElementApi;

/// One document's watch for a focus move.
#[derive(Default)]
pub(super) struct Watch {
    /// The focus owner when a move may have begun, while a check is armed.
    before: Cell<Option<Option<NodeId>>>,
    /// The armed move scrolls its target into view, as the web's Tab and
    /// `focus()` do; a press's focus does not.
    reveal: Cell<bool>,
}

thread_local! {
    /// Where libero's last `focus()` went, until the flush. See [`clicked`].
    static REQUESTED: Cell<Option<NodeId>> = const { Cell::new(None) };
}

pub(super) fn requested(node_id: NodeId) {
    REQUESTED.set(Some(node_id));
}

/// A click has bubbled out, and Blitz focuses a pressed checkbox or label's input next (the
/// web: on the press). A `focus()` a handler made is made again after that.
pub(super) fn clicked() {
    let (Some(node_id), Some(anchor)) = (REQUESTED.take(), anchor()) else {
        return;
    };
    defer(&anchor, move |doc| {
        if doc
            .get_node(node_id)
            .is_some_and(|node| node.flags.is_in_document())
        {
            doc.set_focus_to(node_id);
        }
    });
}

/// Arms a check against where focus is now. The first arm since the last check
/// keeps its owner, so two moves in one poll compare against the start.
pub(super) fn watch(document: &BaseDocument) {
    let Some(doc) = doc() else {
        return;
    };
    if doc.focus.before.get().is_none() {
        doc.focus.before.set(Some(document.get_focussed_node_id()));
    }
    flush_soon();
}

/// [`watch`] for a move the web scrolls into view: Tab and `focus()`.
pub(super) fn watch_revealing(document: &BaseDocument) {
    watch(document);
    if let Some(doc) = doc() {
        doc.focus.reveal.set(true);
    }
}

/// A Tab reaching [`Listener`](super::Listener): Blitz moves focus after the
/// dispatch, unless a handler prevented it.
pub(super) fn keyed(event: &Event<KeyboardData>) {
    if event.key() != Key::Named(NamedKey::Tab) || !event.default_action_enabled() {
        return;
    }
    if let Some(doc) = anchor().as_ref().and_then(|anchor| anchor.free_doc()) {
        watch_revealing(&doc);
    }
}

/// Scrolls an armed move's target into view; disarms once Blitz has dispatched the move's own
/// events, which [`focus_entered_from`] answers for.
pub(super) fn check(doc: &Doc) {
    REQUESTED.set(None);
    let revealing = doc.focus.reveal.replace(false);
    let Some(before) = doc.focus.before.get() else {
        return;
    };
    let Some(anchor) = doc.anchor() else {
        return;
    };
    let Some((now, waiting)) = anchor
        .free_doc()
        .map(|doc| (doc.get_focussed_node_id(), doc.has_pending_events()))
    else {
        return;
    };
    // `Outlet`'s mount runs outside the document's borrow.
    if let Some(now) = now.filter(|&id| now != before && revealing && Some(id) != doc.wrapper_id())
    {
        let mut document = anchor.doc_mut();
        if now != document.root_element().id {
            reveal(&mut document, now);
        }
    }
    match waiting {
        true => flush_soon(),
        false => doc.focus.before.set(None),
    }
}

/// As the web's `relatedTarget`, during an armed move's own `focusin`: `<html>`, the wrapper or a
/// removed node read as `<body>`.
pub(in crate::platform::backend) fn focus_entered_from(
    boundary: &str,
) -> Option<Option<Box<dyn ElementApi>>> {
    let state = doc()?;
    let anchor = state.anchor()?;
    let before = state.focus.before.get()?;
    let doc = anchor.free_doc()?;
    let from = before.filter(|&id| {
        id != doc.root_element().id
            && Some(id) != state.wrapper_id()
            && doc
                .get_node(id)
                .is_some_and(|node| node.flags.is_in_document())
    });
    let Some(node_id) = from else {
        return Some(None);
    };
    let hosts = doc.query_selector_all(boundary).ok()?;
    if ancestors(&doc, node_id).any(|id| hosts.contains(&id)) {
        return None;
    }
    drop(doc);
    Some(Some(Box::new(BlitzElement { anchor, node_id })))
}

/// Blitz fires `focusout` once focus has moved, so the focused node is the answer.
pub(in crate::platform::backend) fn focus_lands_in(boundary: &str) -> bool {
    let Some(anchor) = anchor() else {
        return false;
    };
    let Some(doc) = anchor.free_doc() else {
        return false;
    };
    let (Some(now), Ok(hosts)) = (doc.get_focussed_node_id(), doc.query_selector_all(boundary))
    else {
        return false;
    };
    ancestors(&doc, now).any(|id| hosts.contains(&id))
}
