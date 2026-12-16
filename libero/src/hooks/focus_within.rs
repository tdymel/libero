use std::rc::Rc;

use dioxus::prelude::*;

use crate::platform::{ElementApi, focus_entered_from, focus_visible};

type OnChange = Rc<dyn Fn(FocusChange)>;

/// Focus arriving in or leaving one element of a [`use_focus_within`] group.
pub(crate) struct FocusChange<'a> {
    /// Its index in the group.
    pub(crate) element: usize,
    /// Focus arrived in it (`focusin`), else it left (`focusout`): where to, it has not said.
    pub(crate) within: bool,
    event: &'a Event<FocusData>,
}

impl FocusChange<'_> {
    /// [`focus_visible`] of the `focusin`.
    pub(crate) fn focus_visible(&self) -> Option<bool> {
        focus_visible(self.event)
    }

    /// [`focus_entered_from`] of the `focusin`.
    pub(crate) fn entered_from(&self, boundary: &str) -> Option<Option<Box<dyn ElementApi>>> {
        focus_entered_from(self.event, boundary)
    }
}

/// The focus listeners of a [`use_focus_within`] group, for its elements.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct FocusWithin {
    current: CopyValue<OnChange>,
}

impl FocusWithin {
    /// The `focusin` (or `focus`) listener of the group's element `element`.
    pub(crate) fn focusin(&self, element: usize) -> impl FnMut(Event<FocusData>) + 'static {
        self.listener(element, true)
    }

    /// The `focusout` (or `blur`) listener of the group's element `element`.
    pub(crate) fn focusout(&self, element: usize) -> impl FnMut(Event<FocusData>) + 'static {
        self.listener(element, false)
    }

    fn listener(&self, element: usize, within: bool) -> impl FnMut(Event<FocusData>) + 'static {
        let focus = *self;
        move |event| {
            let onchange = focus.current.peek().clone();
            onchange(FocusChange {
                element,
                within,
                event: &event,
            });
        }
    }

    /// Replaces `onchange`, as a render of the hook does.
    pub(crate) fn watch(&self, onchange: impl Fn(FocusChange) + 'static) {
        let mut current = self.current;
        current.set(Rc::new(onchange));
    }
}

/// Calls the latest render's `onchange` as focus enters or leaves an element its
/// listeners are on.
pub(crate) fn use_focus_within(onchange: impl Fn(FocusChange) + 'static) -> FocusWithin {
    let focus = FocusWithin {
        current: use_hook(|| CopyValue::new(Rc::new(|_: FocusChange| {}) as OnChange)),
    };
    focus.watch(onchange);
    focus
}
