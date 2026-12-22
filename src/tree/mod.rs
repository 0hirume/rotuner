mod action;
mod element;
mod json;
mod rules;
mod selector;

#[cfg(test)]
mod tests;

pub(crate) use self::{
    action::{Action, apply},
    element::Element,
    json::{remove as json_remove, set as json_set},
    rules::Rules,
    selector::{Selector, glob},
};
