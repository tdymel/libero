mod edge_scroll;

use dioxus::{
    html::{PointerId, input_data::MouseButton},
    prelude::*,
};

pub(crate) use edge_scroll::edge_scroll_step;

use crate::{
    hooks::ElementHandle,
    platform::{self, ElementApi},
    sx::{Sx, sx},
};

/// A pointer position in client coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragPoint {
    /// CSS px from the viewport's left edge.
    pub x: f64,
    /// CSS px from the viewport's top edge.
    pub y: f64,
}

/// Where the pointer went down. Measure the drag's geometry here: the only
/// moment the layout is known to be settled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragStart {
    /// The pointer's position at the press.
    pub client: DragPoint,
    /// Abandons the drag, at once or after a measuring round-trip. Called at
    /// once, no move or end is reported for this press.
    pub cancel: Callback<()>,
}

/// A pointer move during a drag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragMove {
    /// Where the pointer went down.
    pub start: DragPoint,
    /// Where the pointer is now.
    pub client: DragPoint,
}

impl DragMove {
    /// How far the pointer moved since the drag started.
    pub fn delta(&self) -> DragPoint {
        DragPoint {
            x: self.client.x - self.start.x,
            y: self.client.y - self.start.y,
        }
    }
}

/// What [`use_drag`] takes.
pub struct DragOptions {
    /// Takes pointer capture and the move/up/cancel handlers: the element
    /// owning the geometry, not the grab handle.
    pub capture: ElementHandle,
    /// Vetoes by calling [`DragStart::cancel`], not by returning: measuring
    /// may take a round-trip. The press's default (focus, compatibility mouse
    /// events) is already prevented, even for a press this vetoes.
    pub onstart: Callback<DragStart>,
    /// Every pointer move while the drag lasts.
    pub onmove: Callback<DragMove>,
    /// Once, on release or cancel of a drag that started.
    pub onend: Callback<()>,
}

/// The one pointer a drag follows, and where it went down.
#[derive(Clone, Copy, PartialEq)]
struct ActiveDrag {
    pointer_id: PointerId,
    start: DragPoint,
}

/// Handlers to spread onto the two elements a drag involves.
#[derive(Clone, Copy)]
pub struct Drag {
    /// `true` from the drag's start to its end.
    pub dragging: ReadSignal<bool>,
    /// The grab handle.
    pub onpointerdown: Callback<Event<PointerData>>,
    /// The capture element.
    pub onpointermove: Callback<Event<PointerData>>,
    /// The capture element.
    pub onpointerup: Callback<Event<PointerData>>,
    /// The capture element.
    pub onpointercancel: Callback<Event<PointerData>>,
}

/// Pointer plumbing for a drag: capture, a start point, client-space deltas
/// against it, and one end path off release and cancel.
///
/// Give the handle [`drag_handle_sx`], or a touch never produces a move. On
/// the web the hook focuses the pressed tab stop; elsewhere focus in `onstart`.
///
/// ```rust
/// # use dioxus::prelude::*;
/// # use libero::components::Box;
/// # use libero::hooks::{DragMove, DragOptions, drag_handle_sx, use_drag, use_element};
/// # fn app() -> Element {
/// let track = use_element();
/// let mut x = use_signal(|| 0.0);
/// let drag = use_drag(DragOptions {
///     capture: track,
///     onstart: Callback::new(|_| {}),
///     onmove: Callback::new(move |step: DragMove| x.set(step.delta().x)),
///     onend: Callback::new(|()| {}),
/// });
///
/// rsx! {
///     Box {
///         onmounted: track.mount(),
///         onpointermove: move |event| drag.onpointermove.call(event),
///         onpointerup: move |event| drag.onpointerup.call(event),
///         onpointercancel: move |event| drag.onpointercancel.call(event),
///         Box {
///             onpointerdown: move |event| drag.onpointerdown.call(event),
///             sx: drag_handle_sx(),
///             style: "translate: {x}px",
///             "Drag me"
///         }
///     }
/// }
/// # }
/// ```
///
/// Docs: <https://libero-ui.dev/hooks/use-drag>
pub fn use_drag(options: DragOptions) -> Drag {
    use_drag_with(options, false)
}

/// How far, in CSS px, a touch on a [`use_sideways_drag`] control moves
/// sideways before it drags. Android's touch slop is 8dp.
const SIDEWAYS_SLOP: f64 = 8.0;

/// How far a mouse or pen moves before a [`use_distance_drag`] drags.
const MOUSE_SLOP: f64 = 4.0;

/// When a press turns into a drag.
#[derive(Clone, Copy, PartialEq)]
enum Activation {
    /// At once.
    Press,
    /// A touch once it moves sideways; see [`use_sideways_drag`].
    Sideways,
    /// Once it moves a few px; see [`use_distance_drag`].
    Distance,
}

/// [`use_drag`] that drags only once the pointer moved a few px, so a click on
/// the handle stays a click: no `onstart` or `onend` for it.
pub(crate) fn use_distance_drag(options: DragOptions) -> Drag {
    use_drag_inner(options, Activation::Distance, None, None)
}

/// [`use_distance_drag`] whose pointer cancel calls `oncancel`, not `onend`:
/// for a drag that commits on release, as a reorder.
pub(crate) fn use_distance_drag_cancel(options: DragOptions, oncancel: Callback<()>) -> Drag {
    use_drag_inner(options, Activation::Distance, None, Some(oncancel))
}

/// [`use_drag`] whose pointer cancel calls `oncancel`, not `onend`.
pub(crate) fn use_drag_cancel(options: DragOptions, oncancel: Callback<()>) -> Drag {
    use_drag_inner(options, Activation::Press, None, Some(oncancel))
}

/// [`use_drag`] for a horizontal control on a page that scrolls, as a native
/// Android slider: a touch drags once it moves sideways, a tap jumps on release,
/// and a vertical swipe scrolls the page. Give it [`sideways_drag_sx`].
///
/// `grabs` answers, at a touch's press, whether it may drag at all; one that
/// may not only taps, and moving drops it (1059). A mouse always drags.
///
/// A tap calls `onend` right after `onstart`: an `onstart` that measures first
/// must hold the end back until it has run.
pub(crate) fn use_sideways_drag(options: DragOptions, grabs: Callback<(), bool>) -> Drag {
    use_drag_inner(options, Activation::Sideways, Some(grabs), None)
}

/// [`use_sideways_drag`] while `sideways`, else a drag from the press: for a
/// slider that may stand upright, where no swipe scrolls past it.
pub(crate) fn use_sideways_drag_if(
    options: DragOptions,
    grabs: Callback<(), bool>,
    sideways: bool,
) -> Drag {
    let activation = match sideways {
        true => Activation::Sideways,
        false => Activation::Press,
    };
    use_drag_inner(options, activation, Some(grabs), None)
}

/// `touch-action: pan-y` for a [`use_sideways_drag`] control: the browser
/// keeps a vertical swipe and cancels the pointer.
pub(crate) fn sideways_drag_sx() -> Sx {
    sx().touch_action("pan-y")
}

/// [`use_sideways_drag`] while `sideways`, else [`use_drag`]: for a control
/// whose axis can change between renders.
pub(crate) fn use_drag_with(options: DragOptions, sideways: bool) -> Drag {
    let activation = if sideways {
        Activation::Sideways
    } else {
        Activation::Press
    };
    use_drag_inner(options, activation, None, None)
}

/// A press not yet moved far enough to be a drag.
#[derive(Clone, Copy)]
struct Pending {
    press: ActiveDrag,
    /// `false`: a tap or nothing.
    grabs: bool,
    /// Set for a [`Activation::Distance`] press: how far it must move.
    slop: Option<f64>,
}

/// What a move by `dx`, `dy` from the press does to a [`Pending`] one.
#[derive(Debug, PartialEq)]
enum PendingStep {
    Wait,
    Drop,
    Begin,
}

impl Pending {
    fn step(&self, dx: f64, dy: f64) -> PendingStep {
        let moved = dx.hypot(dy);
        if let Some(slop) = self.slop {
            return match moved >= slop {
                true => PendingStep::Begin,
                false => PendingStep::Wait,
            };
        }
        // No longer a tap, and not allowed to drag.
        if !self.grabs {
            return match moved >= SIDEWAYS_SLOP {
                true => PendingStep::Drop,
                false => PendingStep::Wait,
            };
        }
        // Mostly down past the slop: a scroll's or a sheet's swipe, as the web's cancel (4994).
        if dy.abs() >= SIDEWAYS_SLOP && dy.abs() > dx.abs() {
            return PendingStep::Drop;
        }
        // Not yet sideways: wait, the browser cancels a swipe it scrolls.
        match dx.abs() < SIDEWAYS_SLOP || dx.abs() <= dy.abs() {
            true => PendingStep::Wait,
            false => PendingStep::Begin,
        }
    }
}

thread_local! {
    /// The pointer a drag handle took at its press, for an ancestor's edge swipe (4741).
    static CLAIMED: std::cell::Cell<Option<PointerId>> = const { std::cell::Cell::new(None) };
}

/// Claims `pointer_id`'s press for the press's own dispatch only: a press released
/// elsewhere or vetoed leaves no claim for a later press with that id (5008).
pub(crate) fn claim_press(pointer_id: PointerId) {
    CLAIMED.set(Some(pointer_id));
    // Tasks run after the dispatch, once every ancestor saw the press.
    dioxus::core::spawn_forever(async move { release_press_claim(pointer_id) });
}

/// Whether a drag handle took `pointer_id`'s press; handles fire before the ancestors
/// a press bubbles to. Takes the claim.
pub(crate) fn take_press_claim(pointer_id: PointerId) -> bool {
    CLAIMED.take() == Some(pointer_id)
}

fn release_press_claim(pointer_id: PointerId) {
    if CLAIMED.get() == Some(pointer_id) {
        CLAIMED.set(None);
    }
}

fn client_point(event: &Event<PointerData>) -> DragPoint {
    let coordinates = event.client_coordinates();
    DragPoint {
        x: coordinates.x,
        y: coordinates.y,
    }
}

fn use_drag_inner(
    options: DragOptions,
    activation: Activation,
    grabs: Option<Callback<(), bool>>,
    oncancel: Option<Callback<()>>,
) -> Drag {
    let DragOptions {
        capture,
        onstart,
        onmove,
        onend,
    } = options;

    let mut active = use_signal(|| Option::<ActiveDrag>::None);
    let mut dragging = use_signal(|| false);
    let mut pending = use_signal(|| Option::<Pending>::None);

    // A vetoed press is no handle's: an ancestor's edge swipe may take it.
    let cancel = use_callback(move |()| {
        if let Some(drag) = *active.peek() {
            release_press_claim(drag.pointer_id);
        }
        active.set(None);
        dragging.set(false);
    });

    let track = use_callback(move |event: Event<PointerData>| {
        let Some(drag) = active() else {
            return;
        };
        // A second finger on the same element is not this drag.
        if event.pointer_id() != drag.pointer_id {
            return;
        }
        if platform::released_unseen(&event) {
            active.set(None);
            dragging.set(false);
            return onend.call(());
        }
        onmove.call(DragMove {
            start: drag.start,
            client: client_point(&event),
        });
    });

    // Ends the drag `event`'s pointer follows; `true` when the OS revoked it.
    let finish = use_callback(move |(event, revoked): (Event<PointerData>, bool)| {
        let Some(drag) = active() else {
            return;
        };
        if event.pointer_id() != drag.pointer_id {
            return;
        }
        active.set(None);
        dragging.set(false);
        match oncancel {
            Some(oncancel) if revoked => oncancel.call(()),
            _ => onend.call(()),
        }
    });
    let end = use_callback(move |event: Event<PointerData>| finish.call((event, false)));

    // Starts the drag `event`'s pointer went down for at `client`; `false` if
    // `onstart` cancelled it.
    let begin = use_callback(move |(event, client): (Event<PointerData>, DragPoint)| {
        // Active before `onstart`, so a synchronous `cancel` clears it rather
        // than being overwritten.
        let drag = ActiveDrag {
            pointer_id: event.pointer_id(),
            start: client,
        };
        active.set(Some(drag));
        dragging.set(true);

        onstart.call(DragStart { client, cancel });
        if active.peek().is_none() {
            return false;
        }

        // `prevent_default` also cancelled the focus the press would bring.
        if let Some(within) = capture.mounted() {
            platform::focus_pressed(&event, &within);
        }

        // Where neither works, this costs out-of-element tracking, not the drag.
        if capture.set_pointer_capture(event.pointer_id()).is_err() {
            platform::follow_pointer(&event);
        }
        // iOS WebKit at times sends the release past the capture (3603); after the handle's
        // own release this finds the drag over.
        platform::on_pointer_release(
            drag.pointer_id,
            Callback::new(move |()| {
                if *active.peek() == Some(drag) {
                    active.set(None);
                    dragging.set(false);
                    onend.call(());
                }
            }),
        );
        true
    });

    let onpointerdown = use_callback(move |event: Event<PointerData>| {
        // A right- or middle-click must not drag; an unreported button (some
        // webviews, and touch) still counts as primary.
        if matches!(event.trigger_button(), Some(button) if button != MouseButton::Primary)
            || active.read().is_some()
            // Uncaptured, a distance press released outside never ends: a new one replaces it.
            || pending.read().is_some_and(|pending| pending.slop.is_none())
        {
            return;
        }
        // Before `onstart`, which may veto later than the press can still be prevented (5009).
        event.prevent_default();
        claim_press(event.pointer_id());
        let client = client_point(&event);
        let press = ActiveDrag {
            pointer_id: event.pointer_id(),
            start: client,
        };
        let touch = event.pointer_type() == "touch";
        match activation {
            Activation::Sideways if touch => pending.set(Some(Pending {
                press,
                grabs: grabs.is_none_or(|grabs| grabs.call(())),
                slop: None,
            })),
            Activation::Distance => {
                // The press keeps its focus even if it never drags.
                if let Some(within) = capture.mounted() {
                    platform::focus_pressed(&event, &within);
                }
                pending.set(Some(Pending {
                    press,
                    grabs: true,
                    slop: Some(if touch { SIDEWAYS_SLOP } else { MOUSE_SLOP }),
                }));
            }
            _ => {
                begin.call((event, client));
            }
        }
    });

    let onpointermove = use_callback(move |event: Event<PointerData>| {
        let Some(waiting) = *pending.peek() else {
            track.call(event);
            return;
        };
        let press = waiting.press;
        if event.pointer_id() != press.pointer_id {
            return;
        }
        let client = client_point(&event);
        match waiting.step(client.x - press.start.x, client.y - press.start.y) {
            PendingStep::Wait => {}
            PendingStep::Drop => pending.set(None),
            PendingStep::Begin => {
                pending.set(None);
                if begin.call((event.clone(), press.start)) {
                    track.call(event);
                }
            }
        }
    });

    // A touch released before it moved is a tap: start and end at once. A
    // distance press is a click, reported to nobody.
    let onpointerup = use_callback(move |event: Event<PointerData>| {
        release_press_claim(event.pointer_id());
        let Some(Pending { press, slop, .. }) = *pending.peek() else {
            end.call(event);
            return;
        };
        if event.pointer_id() != press.pointer_id {
            return;
        }
        pending.set(None);
        if slop.is_none() && begin.call((event.clone(), press.start)) {
            end.call(event);
        }
    });

    // The OS can revoke a pointer mid-drag; without this the drag sticks. A
    // pending touch the page scrolled is dropped unreported.
    let onpointercancel = use_callback(move |event: Event<PointerData>| {
        release_press_claim(event.pointer_id());
        if pending
            .peek()
            .is_some_and(|pending| pending.press.pointer_id == event.pointer_id())
        {
            pending.set(None);
            return;
        }
        finish.call((event, true));
    });

    Drag {
        dragging: dragging.into(),
        onpointerdown,
        onpointermove,
        onpointerup,
        onpointercancel,
    }
}

/// Where a measure started at the press stands.
enum Early<T: 'static> {
    Idle,
    Waiting(usize),
    Ready(usize, Option<T>),
    Claimed(usize, Callback<Option<T>>),
}

/// A drag's measure started at the press of item `key`, so the drag that
/// follows a few px later need not wait a WebView round-trip for it (todo 2018).
pub(crate) struct EarlyMeasure<T: 'static>(CopyValue<Early<T>>);

impl<T: 'static> Clone for EarlyMeasure<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for EarlyMeasure<T> {}

/// See [`EarlyMeasure`].
pub(crate) fn use_early_measure<T: 'static>() -> EarlyMeasure<T> {
    use_hook(|| EarlyMeasure(CopyValue::new(Early::Idle)))
}

impl<T: 'static> EarlyMeasure<T> {
    /// Measures for `key` through `begin`, which reports to the callback it gets;
    /// with `measure` off it only drops an older press's measure.
    pub(crate) fn press(self, key: usize, measure: bool, begin: impl FnOnce(Callback<Option<T>>)) {
        let mut state = self.0;
        if !measure {
            state.set(Early::Idle);
            return;
        }
        state.set(Early::Waiting(key));
        let landed = Callback::new(
            move |measured: Option<T>| match state.replace(Early::Idle) {
                Early::Claimed(at, started) if at == key => started.call(measured),
                Early::Waiting(at) if at == key => state.set(Early::Ready(at, measured)),
                other => state.set(other),
            },
        );
        #[cfg(test)]
        let landed = held_measure::gate(landed);
        begin(landed);
    }

    /// Hands `key`'s measure to `started`, now or once it lands; `false` if none was started.
    pub(crate) fn claim(self, key: usize, started: Callback<Option<T>>) -> bool {
        let mut state = self.0;
        match state.replace(Early::Idle) {
            Early::Ready(at, measured) if at == key => started.call(measured),
            Early::Waiting(at) if at == key => state.set(Early::Claimed(at, started)),
            other => {
                state.set(other);
                return false;
            }
        }
        true
    }
}

/// Tests only (todo 4432): while held, a press's measure lands at [`held_measure::release`],
/// so a test can change the list between the measure and its landing.
#[cfg(test)]
pub(crate) mod held_measure {
    use std::cell::RefCell;

    use dioxus::prelude::Callback;

    type Landing = Box<dyn FnOnce()>;

    thread_local! {
        static HELD: RefCell<Option<Vec<Landing>>> = const { RefCell::new(None) };
    }

    /// Holds the landings of measures that end from now on.
    pub(crate) fn hold() {
        HELD.with(|held| *held.borrow_mut() = Some(Vec::new()));
    }

    /// Lands the held measures and stops holding; how many landed.
    pub(crate) fn release() -> usize {
        let parked = HELD
            .with(|held| held.borrow_mut().take())
            .unwrap_or_default();
        let landed = parked.len();
        parked.into_iter().for_each(|land| land());
        landed
    }

    pub(super) fn gate<T: 'static>(landed: Callback<Option<T>>) -> Callback<Option<T>> {
        Callback::new(move |measured: Option<T>| {
            let land: Landing = Box::new(move || landed.call(measured));
            let parked = HELD.with(|held| match held.borrow_mut().as_mut() {
                Some(parked) => {
                    parked.push(land);
                    None
                }
                None => Some(land),
            });
            if let Some(land) = parked {
                land();
            }
        })
    }
}

/// `touch-action: none` for a drag handle: without it a touch scrolls and no
/// `pointermove` arrives.
///
/// A filled knob's focus ring turns white on white outside it: inset it with
/// `focus_visible(sx().outline_offset("-4px"))`.
pub fn drag_handle_sx() -> Sx {
    sx().touch_action("none")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pending(grabs: bool, slop: Option<f64>) -> Pending {
        let start = DragPoint { x: 0.0, y: 0.0 };
        Pending {
            press: ActiveDrag {
                pointer_id: PointerId::from_raw(1),
                start,
            },
            grabs,
            slop,
        }
    }

    #[test]
    fn a_distance_press_begins_once_it_moved_its_slop_any_way() {
        let press = pending(true, Some(MOUSE_SLOP));
        assert_eq!(press.step(2.0, 2.0), PendingStep::Wait);
        assert_eq!(press.step(0.0, -4.0), PendingStep::Begin);
    }

    #[test]
    fn a_sideways_touch_begins_only_moving_more_across_than_down() {
        let press = pending(true, None);
        assert_eq!(press.step(7.0, 0.0), PendingStep::Wait);
        assert_eq!(press.step(6.0, 7.0), PendingStep::Wait);
        assert_eq!(press.step(-10.0, 3.0), PendingStep::Begin);
    }

    #[test]
    fn a_sideways_touch_drops_once_it_moved_its_slop_mostly_down() {
        let press = pending(true, None);
        assert_eq!(press.step(2.0, 7.0), PendingStep::Wait);
        assert_eq!(press.step(10.0, 12.0), PendingStep::Drop);
        assert_eq!(press.step(0.0, -9.0), PendingStep::Drop);
        assert_eq!(press.step(12.0, 10.0), PendingStep::Begin);
    }

    #[test]
    fn a_press_claim_ends_with_its_dispatch() {
        let mut dom = VirtualDom::new(|| {
            use_hook(|| {
                claim_press(PointerId::from_raw(7));
                assert!(take_press_claim(PointerId::from_raw(7)));
                // Released outside the capture element: no up clears it.
                claim_press(PointerId::from_raw(8));
            });
            rsx! {}
        });
        dom.rebuild_in_place();
        dom.process_events();
        assert!(!take_press_claim(PointerId::from_raw(8)));
    }

    #[test]
    fn a_touch_that_may_not_grab_drops_once_it_is_no_tap() {
        let press = pending(false, None);
        assert_eq!(press.step(5.0, 0.0), PendingStep::Wait);
        assert_eq!(press.step(20.0, 0.0), PendingStep::Drop);
    }
}
