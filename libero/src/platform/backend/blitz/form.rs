use std::rc::Rc;

use blitz_dom::{BaseDocument, local_name, node::ElementData};
use blitz_traits::events::{BlitzSubmitEvent, DomEvent, DomEventData, EventDispatchSource};
use dioxus::{html::FormValue, prelude::*};
use dioxus_native_dom::{NodeHandle, NodeId};

use super::FreeDoc;
use super::{activate, defer};

/// The form a control belongs to: its `form` attribute's, else the nearest around it.
pub(super) fn owning_form(doc: &BaseDocument, node_id: NodeId) -> Option<NodeId> {
    if let Some(id) = doc
        .get_node(node_id)?
        .element_data()?
        .attr(local_name!("form"))
    {
        return doc.get_element_by_id(id);
    }
    let mut next = doc.get_node(node_id)?.parent;
    while let Some(id) = next {
        let node = doc.get_node(id)?;
        if node
            .element_data()
            .is_some_and(|element| &*element.name.local == "form")
        {
            return Some(id);
        }
        next = node.parent;
    }
    None
}

/// Input types that block implicit submission when a form has no submit
/// button and more than one of them (HTML's "implicit submission").
const BLOCKING: &[&str] = &[
    "text",
    "search",
    "url",
    "tel",
    "email",
    "password",
    "date",
    "month",
    "week",
    "time",
    "datetime-local",
    "number",
];

fn is_input_of(element: &ElementData, types: &[&str]) -> bool {
    &*element.name.local == "input"
        && types.contains(
            &element
                .attr(local_name!("type"))
                .unwrap_or("text")
                .to_ascii_lowercase()
                .as_str(),
        )
}

/// Enter in a text field or box of `form`, by the web's implicit submission: a click on its first
/// submit button, else a `submit` where the field is the only one. Blitz counts only inputs
/// with a `type` and asks no button. Whether the key was one.
pub(in crate::platform::backend) fn submit_on_enter(form: &Rc<MountedData>) -> bool {
    let Some(anchor) = form.downcast::<NodeHandle>() else {
        return false;
    };
    let form = anchor.node_id();
    let Some((button, alone)) = anchor.free_doc().and_then(|doc| {
        let focused = doc.get_focussed_node_id()?;
        let element = doc.get_node(focused)?.element_data()?;
        let in_field = is_input_of(element, BLOCKING);
        if !in_field && !is_input_of(element, &["checkbox", "radio"]) {
            return None;
        }
        if owning_form(&doc, focused) != Some(form) {
            return None;
        }
        let owned: Vec<_> = doc
            .query_selector_all("button, input")
            .ok()?
            .into_iter()
            .filter(|&id| owning_form(&doc, id) == Some(form))
            .filter_map(|id| Some((id, doc.get_node(id)?.element_data()?)))
            .collect();
        let button = owned
            .iter()
            .find(|(_, element)| element.is_submit_button())
            .map(|&(id, _)| id);
        let fields = owned
            .iter()
            .filter(|(_, element)| is_input_of(element, BLOCKING))
            .count();
        Some((button, in_field && fields == 1))
    }) else {
        return false;
    };
    match button {
        Some(button) => activate::click(anchor, button),
        None if alone => submit(anchor, form),
        None => {}
    }
    true
}

/// Queues a `submit` on `form`, as [`activate::click`] its click.
pub(super) fn submit(anchor: &NodeHandle, form: NodeId) {
    defer(anchor, move |doc| {
        if !doc
            .get_node(form)
            .is_some_and(|node| node.flags.is_in_document())
        {
            return;
        }
        let now = doc.frame_time();
        doc.queue_event(DomEvent::new(
            form,
            DomEventData::Submit(BlitzSubmitEvent { submitter: None }),
            EventDispatchSource::Script,
            now,
        ));
    });
}

/// What a `<select>` posts: its selected options, else a single one's
/// first option, as the web picks. Blitz changes none on input.
fn chosen(doc: &BaseDocument, select: NodeId, multiple: bool) -> Vec<String> {
    let Ok(options) = doc.query_selector_all_in(select, "option") else {
        return Vec::new();
    };
    let options: Vec<_> = options
        .into_iter()
        .filter_map(|id| {
            let node = doc.get_node(id)?;
            let option = node.element_data()?;
            let value = option
                .attr(local_name!("value"))
                .map(str::to_string)
                .unwrap_or_else(|| node.text_content().trim().to_string());
            let selected = option
                .attr(local_name!("selected"))
                .is_some_and(|selected| selected != "false");
            let disabled = option.attr(local_name!("disabled")).is_some();
            Some((value, selected, disabled))
        })
        .collect();
    let mut chosen = options
        .iter()
        .filter(|(_, selected, disabled)| *selected && !disabled);
    match multiple {
        true => chosen.map(|(value, ..)| value.clone()).collect(),
        false => chosen
            .next()
            .or_else(|| options.iter().find(|(_, _, disabled)| !disabled))
            .map(|(value, ..)| vec![value.clone()])
            .unwrap_or_default(),
    }
}

/// The named, enabled `<select>`s of `form`, which Blitz leaves out of what a submit posts.
pub(in crate::platform::backend) fn select_values(
    form: &Rc<MountedData>,
) -> Vec<(String, FormValue)> {
    let Some(form) = form.downcast::<NodeHandle>() else {
        return Vec::new();
    };
    let Some(doc) = form.free_doc() else {
        return Vec::new();
    };
    let form_id = form.node_id();
    let Ok(selects) = doc.query_selector_all("select[name]:not([disabled])") else {
        return Vec::new();
    };
    selects
        .into_iter()
        .filter(|&id| owning_form(&doc, id) == Some(form_id))
        .filter_map(|id| Some((id, doc.get_node(id)?.element_data()?)))
        .flat_map(|(id, element)| {
            let name = element.attr(local_name!("name")).unwrap_or_default();
            chosen(&doc, id, element.attr(local_name!("multiple")).is_some())
                .into_iter()
                .map(|value| (name.to_string(), FormValue::Text(value)))
                .collect::<Vec<_>>()
        })
        .collect()
}
