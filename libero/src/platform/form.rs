use std::rc::Rc;

use dioxus::{
    html::{FileData, FormData, FormValue, HasFileData, HasFormData},
    prelude::*,
};

use super::backend;

/// Whether a `<fieldset>`'s legend sits outside its content box, clear of a
/// flex `gap`. Blitz lays it out as the first flex item, a gap below it.
pub(crate) fn lifts_legends() -> bool {
    backend::LIFTS_LEGENDS
}

/// A `submit` the renderer cannot send from code, for `Form`'s own handler. Carries no values.
pub(crate) fn submit_event() -> FormEvent {
    Event::new(Rc::new(FormData::new(Submitted(Vec::new()))), false)
}

/// Enter in a field of `form`, where the renderer's implicit submission is not the web's
/// (Blitz): runs the web's and prevents the press.
pub(crate) fn submit_on_enter(event: &KeyboardEvent, form: Option<Rc<MountedData>>) {
    if event.key() == Key::Named(NamedKey::Enter)
        && event.default_action_enabled()
        && !event.is_composing()
        && form.is_some_and(|form| backend::submit_on_enter(&form))
    {
        event.prevent_default();
    }
}

/// Whether a `submit` can come before the blur that preceded it has rendered: Blitz runs a
/// finger's blur, click and submit in one go.
pub(crate) const fn submits_unrendered() -> bool {
    backend::SUBMITS_UNRENDERED
}

/// `event` with the values the renderer left out of it: Blitz posts no `<select>`.
pub(crate) fn with_all_values(event: FormEvent, form: Option<Rc<MountedData>>) -> FormEvent {
    let missing = form.map_or_else(Vec::new, |form| backend::select_values(&form));
    if missing.is_empty() {
        return event;
    }
    event.map(|data| {
        let mut values = data.values();
        values.extend(missing);
        FormData::new(Submitted(values))
    })
}

#[derive(Clone)]
struct Submitted(Vec<(String, FormValue)>);

impl HasFormData for Submitted {
    fn value(&self) -> String {
        String::new()
    }

    fn valid(&self) -> bool {
        true
    }

    fn values(&self) -> Vec<(String, FormValue)> {
        self.0.clone()
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl HasFileData for Submitted {
    fn files(&self) -> Vec<FileData> {
        Vec::new()
    }
}
