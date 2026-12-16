use std::rc::Rc;

use dioxus::prelude::*;

use crate::platform::{
    ElementApi, FocusMove, SilentFocusSubscription, focus_entered_from, focus_visible, silent_focus,
};

type Group = Box<dyn Fn() -> Vec<Option<Rc<MountedData>>>>;
type OnChange = Box<dyn Fn(FocusChange)>;

struct Current {
    group: Group,
    onchange: OnChange,
}

/// Focus arriving in or leaving one element of a [`use_focus_within`] group.
pub(crate) struct FocusChange<'a> {
    /// Its index in the group.
    pub(crate) element: usize,
    /// Focus arrived in it (`focusin`), else it left (`focusout`).
    pub(crate) within: bool,
    /// Whether focus is in any element of the group now. `None` where focus
    /// has not landed yet: a `focusout`.
    pub(crate) in_group: Option<bool>,
    source: Source<'a>,
}

/// What reported a [`FocusChange`].
enum Source<'a> {
    Event(&'a Event<FocusData>),
    Move(&'a dyn FocusMove),
}

impl FocusChange<'_> {
    /// [`focus_visible`] of the `focusin`; `None` for a silent move.
    pub(crate) fn focus_visible(&self) -> Option<bool> {
        match self.source {
            Source::Event(event) => focus_visible(event),
            Source::Move(_) => None,
        }
    }

    /// [`focus_entered_from`] of the `focusin`, or of the silent move.
    pub(crate) fn entered_from(&self, boundary: &str) -> Option<Option<Box<dyn ElementApi>>> {
        match self.source {
            Source::Event(event) => focus_entered_from(event, boundary),
            Source::Move(moved) => moved.entered_from(boundary),
        }
    }
}

/// The focus listeners of a [`use_focus_within`] group, for its elements.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct FocusWithin {
    current: CopyValue<Rc<Current>>,
    /// Whether focus is in each element by the events so far. Written off the web only.
    reported: CopyValue<Vec<bool>>,
}

impl FocusWithin {
    /// The `focusin` (or `focus`) listener of the group's element `element`.
    pub(crate) fn focusin(&self, element: usize) -> impl FnMut(Event<FocusData>) + 'static {
        let focus = *self;
        move |event| {
            focus.note(element, true);
            let current = focus.current.peek().clone();
            (current.onchange)(FocusChange {
                element,
                within: true,
                in_group: Some(true),
                source: Source::Event(&event),
            });
        }
    }

    /// The `focusout` (or `blur`) listener of the group's element `element`.
    pub(crate) fn focusout(&self, element: usize) -> impl FnMut(Event<FocusData>) + 'static {
        let focus = *self;
        move |event| {
            focus.note(element, false);
            let current = focus.current.peek().clone();
            (current.onchange)(FocusChange {
                element,
                within: false,
                in_group: None,
                source: Source::Event(&event),
            });
        }
    }

    fn note(&self, element: usize, within: bool) {
        if silent_focus().is_none() {
            return;
        }
        let mut reported = self.reported;
        let mut reported = reported.write();
        if reported.len() <= element {
            reported.resize(element + 1, false);
        }
        reported[element] = within;
    }

    /// Replaces the group and `onchange`, as a render of the hook does.
    pub(crate) fn watch(
        &self,
        group: impl Fn() -> Vec<Option<Rc<MountedData>>> + 'static,
        onchange: impl Fn(FocusChange) + 'static,
    ) {
        let mut current = self.current;
        current.set(Rc::new(Current {
            group: Box::new(group),
            onchange: Box::new(onchange),
        }));
    }
}

/// Calls `onchange` as focus enters or leaves an element of `group`, also for a
/// move no focus event reported (off a removed element on Blitz).
pub(crate) fn use_focus_within(
    group: impl Fn() -> Vec<Option<Rc<MountedData>>> + 'static,
    onchange: impl Fn(FocusChange) + 'static,
) -> FocusWithin {
    let focus = FocusWithin {
        current: use_hook(|| {
            CopyValue::new(Rc::new(Current {
                group: Box::new(Vec::new),
                onchange: Box::new(|_| {}),
            }))
        }),
        reported: use_hook(|| CopyValue::new(Vec::new())),
    };
    focus.watch(group, onchange);
    // Fixed per build, so the hook order holds; the web pays no hook slot.
    if silent_focus().is_some() {
        use_hook(|| {
            let subscription: Option<Box<dyn SilentFocusSubscription>> =
                silent_focus().map(|api| api.on_move(Box::new(move |moved| report(focus, moved))));
            Rc::new(subscription)
        });
    }
    focus
}

/// One silent move, as the changes of each element it moved into or out of, less those
/// the events reported.
fn report(focus: FocusWithin, moved: &dyn FocusMove) {
    let Ok(current) = focus.current.try_peek().map(|current| current.clone()) else {
        return;
    };
    let reported = focus.reported.peek().clone();
    let held: Vec<(bool, bool)> = (current.group)()
        .iter()
        .map(|mounted| {
            mounted.as_ref().map_or((false, false), |mounted| {
                (moved.was_in(mounted), moved.is_in(mounted))
            })
        })
        .collect();
    let in_group = Some(held.iter().any(|&(_, is)| is));
    for (element, within) in changes(&held) {
        if reported.get(element).copied().unwrap_or(false) == within {
            continue;
        }
        focus.note(element, within);
        (current.onchange)(FocusChange {
            element,
            within,
            in_group,
            source: Source::Move(moved),
        });
    }
}

/// Each element whose `(was, is)` differs, as `(index, is)`: those focus left
/// first, so a caller counting moves sees the arrival last, as on the web.
fn changes(held: &[(bool, bool)]) -> Vec<(usize, bool)> {
    [false, true]
        .into_iter()
        .flat_map(|within| {
            held.iter()
                .enumerate()
                .filter(move |&(_, &(was, is))| was != is && is == within)
                .map(move |(element, _)| (element, within))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::changes;

    #[test]
    fn a_move_between_elements_reports_the_one_left_first() {
        assert_eq!(
            changes(&[(false, true), (true, false)]),
            [(1, false), (0, true)]
        );
    }

    #[test]
    fn an_element_that_kept_or_never_held_focus_is_not_reported() {
        assert_eq!(changes(&[(true, true), (false, false)]), []);
        assert_eq!(changes(&[(true, true), (false, true)]), [(1, true)]);
    }
}
