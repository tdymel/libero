use std::{cell::RefCell, rc::Rc};

use dioxus::core::{Attribute, AttributeValue};
use dioxus::{html::PointerId, prelude::*};

use super::{SubscriptionSlot, use_subscription_slot};
use crate::platform::{
    self, ContentSubscription, Dimensions, ElementApi, OBSERVE_ATTR, PlatformError, Read,
    TagCommand, alias_rtl_tag, forget_rtl_tag, is_rtl, is_rtl_by_tag, next_observe_tag,
    observes_by_tag, on_content_change, on_form_reset, on_resize, read_rtl_tag,
};
use crate::utils::bump;

/// A handle to one of this component's own elements, and the only way to reach
/// an element at all.
///
/// It implements [`ElementApi`] on the richest backing the renderer offers: a
/// webview measures and focuses but has no subtree queries. Every call answers
/// [`PlatformError::Unsupported`] until the element is mounted.
#[derive(Clone, Copy, PartialEq)]
pub struct ElementHandle {
    mounted: Signal<Option<Rc<MountedData>>>,
    /// What a WebView finds the element by, see [`attributes`](Self::attributes).
    tag: Option<u64>,
}

impl ElementHandle {
    /// Spread on the element (`..handle.attributes()`) where a WebView has to find
    /// it, as `use_intersection`'s `root`. Empty on the web and Blitz, and on a
    /// handle made by a component rather than `use_element`. On a component with a
    /// handle of its own the component's tag wins, so spread it on a plain element.
    pub fn attributes(&self) -> Vec<Attribute> {
        self.tag
            .map(|tag| {
                Attribute::new(
                    OBSERVE_ATTR,
                    AttributeValue::Text(tag.to_string()),
                    None,
                    false,
                )
            })
            .into_iter()
            .collect()
    }

    pub(crate) fn tag(&self) -> Option<u64> {
        self.tag
    }

    /// The `onmounted` handler that fills this handle in. Prefer
    /// `.element(&handle)` on the `Box` builder, which wires this up.
    pub fn mount(mut self) -> impl FnMut(Event<MountedData>) + 'static {
        move |event| {
            self.mounted.set(Some(event.data()));
            if let Some(tag) = self.tag {
                read_rtl_tag(tag);
            }
        }
    }

    /// Reactive: an effect that reads this re-runs once the element mounts.
    pub fn is_mounted(&self) -> bool {
        self.mounted.read().is_some()
    }

    /// Identifies *which* mount this is. A remount (a portaled dropdown
    /// reopening) leaves [`is_mounted`](Self::is_mounted) unchanged; this changes.
    pub(crate) fn mount_token(&self) -> Option<usize> {
        self.mounted
            .read()
            .as_ref()
            .map(|mounted| Rc::as_ptr(mounted) as *const () as usize)
    }

    /// A handle owned by the current scope, outliving the element's component
    /// (a `FormHandle` a parent holds). Not a hook.
    pub(crate) fn new() -> Self {
        Self {
            mounted: Signal::new(None),
            tag: None,
        }
    }

    /// A handle owned by `owner`, for one made in a child's render that an
    /// ancestor of the child has to read - `Menu`'s submenu boxes.
    pub(crate) fn new_in_scope(owner: ScopeId) -> Self {
        Self {
            mounted: Signal::new_in_scope(None, owner),
            tag: None,
        }
    }

    /// This handle under another WebView tag, for a copy that stands in for `tag`'s element.
    pub(crate) fn retag(self, tag: Option<u64>) -> Self {
        Self { tag, ..self }
    }

    /// This handle under the tag a caller spread on its element, taken off `attributes`:
    /// the element holds one, and every WebView lookup has to find it (5253).
    pub(crate) fn adopt_spread_tag(self, attributes: &mut Vec<Attribute>) -> Self {
        let Some(at) = attributes
            .iter()
            .position(|attribute| attribute.name == OBSERVE_ATTR)
        else {
            return self;
        };
        let tag = match &attributes[at].value {
            AttributeValue::Text(tag) => tag.parse().ok(),
            _ => None,
        };
        if tag.is_some() {
            attributes.remove(at);
        }
        self.retag(tag)
    }

    /// Points this handle at `source`'s element. Reading `source` subscribes the
    /// calling effect, so a copy a portal reads follows the caller's mounts.
    pub(crate) fn follow(&self, source: Option<&ElementHandle>) {
        if let (Some(tag), Some(source)) = (self.tag, source.and_then(|source| source.tag)) {
            alias_rtl_tag(tag, source);
        }
        let next = source.and_then(|source| source.mounted.read().clone());
        let same = match (&*self.mounted.peek(), &next) {
            (Some(now), Some(next)) => Rc::ptr_eq(now, next),
            (now, next) => now.is_none() && next.is_none(),
        };
        if !same {
            let mut mounted = self.mounted;
            mounted.set(next);
        }
    }

    /// Points this handle at an element no `onmounted` reported, a document query's match.
    pub(crate) fn point_at(&self, mounted: Option<Rc<MountedData>>) {
        let mut own = self.mounted;
        own.set(mounted);
    }

    /// Drops a [`new_in_scope`](Self::new_in_scope) handle's signal before its owner does.
    pub(crate) fn release(&self) {
        self.mounted.manually_drop();
    }

    /// The mounted element, for a platform call that needs the node itself.
    pub(crate) fn mounted(&self) -> Option<Rc<MountedData>> {
        self.mounted.peek().clone()
    }

    /// [`mounted`](Self::mounted) that answers `None` once the owner dropped,
    /// for a listener that may outlive it.
    pub(crate) fn try_mounted(&self) -> Option<Rc<MountedData>> {
        self.mounted.try_peek().ok()?.clone()
    }

    /// Whether the element lays out right to left; `false` until it mounts. Not
    /// reactive, so a key handler can ask before it returns. A WebView answers by
    /// the tag, which the element must carry.
    pub(crate) fn is_rtl(&self) -> bool {
        self.mounted.peek().as_ref().is_some_and(is_rtl) || self.tag.is_some_and(is_rtl_by_tag)
    }

    fn get(&self) -> Result<Box<dyn ElementApi>, PlatformError> {
        match self.mounted.read().as_ref() {
            Some(mounted) => Ok(platform::element(mounted)),
            None => Err(PlatformError::Unsupported),
        }
    }

    fn read<T: 'static>(&self, call: impl FnOnce(&dyn ElementApi) -> Read<T>) -> Read<T> {
        match self.get() {
            Ok(element) => call(element.as_ref()),
            Err(error) => Box::pin(std::future::ready(Err(error))),
        }
    }
}

/// A handle to one of this component's own elements.
///
/// ```rust
/// # use dioxus::prelude::*;
/// # use libero::hooks::use_element;
/// # use libero::platform::ElementApi;
/// # fn app() -> Element {
/// let input = use_element();
///
/// rsx! {
///     input { onmounted: input.mount() }
///     button { onclick: move |_| { let _ = input.focus(); }, "Focus the input" }
/// }
/// # }
/// ```
///
/// Docs: <https://libero-ui.dev/hooks/use-element>
pub fn use_element() -> ElementHandle {
    let tag = use_hook(|| observes_by_tag().then(next_observe_tag));
    use_drop(move || {
        if let Some(tag) = tag {
            forget_rtl_tag(tag);
        }
    });
    ElementHandle {
        mounted: use_signal(|| None),
        tag,
    }
}

/// What [`use_content_changes`] returns: the count, and whether an observer feeds it.
#[derive(Clone)]
pub(crate) struct ContentChanges {
    pub(crate) count: ReadSignal<u64>,
    slot: SubscriptionSlot<dyn ContentSubscription>,
}

impl ContentChanges {
    /// An observer is live: a render that changed the subtree bumps `count`.
    pub(crate) fn watching(&self) -> bool {
        self.slot.is_some()
    }
}

/// Counts the changes to `element`'s subtree while `enabled`, so an effect
/// reading it re-runs. Stays `0` where the renderer cannot watch. On a WebView
/// the element must carry [`ElementHandle::attributes`].
pub(crate) fn use_content_changes(element: ElementHandle, enabled: bool) -> ContentChanges {
    // Bumped from the observer, which runs outside every scope.
    let changes = use_signal(|| 0u64);
    let slot = use_subscription_slot::<dyn ContentSubscription>();
    let watched = slot.clone();
    use_effect(use_reactive!(|enabled| {
        let _ = element.mount_token();
        // Dropped first, so a remount never runs two observers.
        watched.clear();
        if !enabled {
            return;
        }
        let watching = element.mounted().and_then(|mounted| {
            on_content_change(&mounted, element.tag(), Box::new(move || bump(changes)))
        });
        watched.set(watching);
    }));
    ContentChanges {
        count: changes.into(),
        slot,
    }
}

/// Runs `onresize` for a `<thead>` or `<tfoot>`, which has no box in Blitz and so reports
/// 0 x 0 there: from sizes libero measures. Elsewhere give it `onresize` itself.
pub(crate) fn use_resize_fallback(
    element: ElementHandle,
    onresize: impl FnMut(Event<ResizeData>) + 'static,
) {
    type Handler = Rc<RefCell<Box<dyn FnMut(Event<ResizeData>)>>>;
    // This render's handler: props it captured may have changed.
    let handler: Handler = use_hook(|| {
        let noop: Box<dyn FnMut(Event<ResizeData>)> = Box::new(|_| {});
        Rc::new(RefCell::new(noop))
    });
    *handler.borrow_mut() = Box::new(onresize);
    let slot = use_subscription_slot::<dyn ContentSubscription>();
    use_effect(move || {
        let _ = element.mount_token();
        slot.clear();
        let handler = handler.clone();
        let watching = element.mounted().and_then(|mounted| {
            on_resize(
                &mounted,
                Box::new(move |event| (handler.borrow_mut())(event)),
            )
        });
        slot.set(watching);
    });
}

/// The raw DOM `<form>` owning `element`, while `enabled`: `Some` with its
/// `reset` count, `None` without one. Stays `None` off the web.
pub(crate) fn use_form_owner(element: ElementHandle, enabled: bool) -> ReadSignal<Option<u32>> {
    use_form_events(element, enabled, false)
}

/// [`use_form_owner`], counting the `submit`s too.
pub(crate) fn use_form_settles(element: ElementHandle, enabled: bool) -> ReadSignal<Option<u32>> {
    use_form_events(element, enabled, true)
}

fn use_form_events(
    element: ElementHandle,
    enabled: bool,
    submits: bool,
) -> ReadSignal<Option<u32>> {
    // Bumped from the listener, which runs outside every scope.
    let owner = use_signal(|| None::<u32>);
    let slot = use_subscription_slot::<dyn ContentSubscription>();
    use_effect(use_reactive!(|enabled| {
        let _ = element.mount_token();
        slot.clear();
        let watching = enabled
            .then(|| element.mounted())
            .flatten()
            .and_then(|mounted| {
                on_form_reset(
                    &mounted,
                    Box::new(move || {
                        let mut owner = owner;
                        let next = owner.peek().unwrap_or(0).wrapping_add(1);
                        owner.set(Some(next));
                    }),
                    submits,
                )
            });
        // Kept across a remount, so a count read before it never repeats.
        let found = watching.is_some().then(|| owner.peek().unwrap_or(0));
        if *owner.peek() != found {
            let mut owner = owner;
            owner.set(found);
        }
        slot.set(watching);
    }));
    owner.into()
}

impl ElementApi for ElementHandle {
    fn focus(&self) -> Result<(), PlatformError> {
        self.get()?.focus()
    }

    fn focus_after_press(&self) -> Result<(), PlatformError> {
        self.get()?.focus_after_press()
    }

    fn blur(&self) -> Result<(), PlatformError> {
        self.get()?.blur()
    }

    /// On a WebView by [`attributes`](Self::attributes)' tag, which the element must carry.
    fn click(&self) -> Result<(), PlatformError> {
        match (self.get()?.click(), self.tag) {
            (Err(PlatformError::Unsupported), Some(tag)) => {
                platform::command_by_tag(tag, TagCommand::Click)
            }
            (result, _) => result,
        }
    }

    fn reset(&self) -> Result<(), PlatformError> {
        self.get()?.reset()
    }

    fn request_submit(&self) -> Result<(), PlatformError> {
        self.get()?.request_submit()
    }

    fn set_files(&self, files: &[dioxus::html::FileData]) -> Result<(), PlatformError> {
        self.get()?.set_files(files)
    }

    /// On a WebView by [`attributes`](Self::attributes)' tag, which the element must carry.
    fn set_indeterminate(&self, indeterminate: bool) -> Result<(), PlatformError> {
        match (self.get()?.set_indeterminate(indeterminate), self.tag) {
            (Err(PlatformError::Unsupported), Some(tag)) => {
                let command = if indeterminate {
                    TagCommand::Mixed
                } else {
                    TagCommand::Unmixed
                };
                platform::command_by_tag(tag, command)
            }
            (result, _) => result,
        }
    }

    /// On a WebView by [`attributes`](Self::attributes)' tag, which the element must carry.
    fn set_value(&self, value: &str) -> Result<(), PlatformError> {
        match (self.get()?.set_value(value), self.tag) {
            (Err(PlatformError::Unsupported), Some(tag)) => platform::set_value_by_tag(tag, value),
            (result, _) => result,
        }
    }

    fn attribute(&self, name: &str) -> Result<Option<String>, PlatformError> {
        self.get()?.attribute(name)
    }

    fn matches(&self, selector: &str) -> Result<bool, PlatformError> {
        self.get()?.matches(selector)
    }

    /// On a WebView by [`attributes`](Self::attributes)' tag, which the element must carry.
    fn select(&self) -> Result<(), PlatformError> {
        match (self.get()?.select(), self.tag) {
            (Err(PlatformError::Unsupported), Some(tag)) => {
                platform::command_by_tag(tag, TagCommand::Select)
            }
            (result, _) => result,
        }
    }

    fn selection_start(&self) -> Option<u32> {
        self.get().ok()?.selection_start()
    }

    fn selection_end(&self) -> Option<u32> {
        self.get().ok()?.selection_end()
    }

    fn set_caret(&self, at: u32) -> Result<(), PlatformError> {
        self.get()?.set_caret(at)
    }

    fn previous_focusable(
        &self,
        selector: &str,
    ) -> Result<Option<Box<dyn ElementApi>>, PlatformError> {
        self.get()?.previous_focusable(selector)
    }

    fn is_focused(&self) -> bool {
        self.get().is_ok_and(|element| element.is_focused())
    }

    /// `false` unmounted: no node. The mounted floor's `true` means a node that
    /// exists but cannot be asked.
    fn is_connected(&self) -> bool {
        self.get().is_ok_and(|element| element.is_connected())
    }

    fn dimensions(&self) -> Read<Dimensions> {
        self.read(|element| element.dimensions())
    }

    fn client_offset(&self) -> Read<(f64, f64)> {
        self.read(|element| element.client_offset())
    }

    fn client_size(&self) -> Read<Dimensions> {
        self.read(|element| element.client_size())
    }

    fn scroll_size(&self) -> Read<Dimensions> {
        self.read(|element| element.scroll_size())
    }

    fn scroll_offset(&self) -> Read<(f64, f64)> {
        self.read(|element| element.scroll_offset())
    }

    fn natural_size(&self) -> Read<Dimensions> {
        self.read(|element| element.natural_size())
    }

    /// On a WebView by [`attributes`](Self::attributes)' tag, which the element
    /// must carry.
    fn computed_px(&self, property: &str) -> Read<Option<f64>> {
        match self.tag {
            Some(tag) => platform::computed_px_by_tag(tag, property),
            None => self.read(|element| element.computed_px(property)),
        }
    }

    fn scroll_to(&self, x: f64, y: f64) -> Result<(), PlatformError> {
        self.get()?.scroll_to(x, y)
    }

    fn scroll_into_view(&self, smooth: bool) -> Result<(), PlatformError> {
        self.get()?.scroll_into_view(smooth)
    }

    fn set_pointer_capture(&self, pointer_id: PointerId) -> Result<(), PlatformError> {
        self.get()?.set_pointer_capture(pointer_id)
    }

    fn query_selector(&self, selector: &str) -> Result<Box<dyn ElementApi>, PlatformError> {
        self.get()?.query_selector(selector)
    }

    fn query_selector_all(
        &self,
        selector: &str,
    ) -> Result<Vec<Box<dyn ElementApi>>, PlatformError> {
        self.get()?.query_selector_all(selector)
    }
}
