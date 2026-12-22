use std::collections::BTreeMap;

use miette::{IntoDiagnostic as _, Result, WrapErr as _, bail, miette};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{element::Element, selector::Selector};

const BUNDLED: &str = include_str!("../../rules/dock.toml");

#[derive(Clone, Default, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rules {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) count: BTreeMap<String, Count>,

    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) propagate: BTreeMap<String, Propagate>,
}

#[derive(Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Count {
    pub(crate) element: String,
    pub(crate) attribute: String,
}

#[derive(Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Propagate {
    pub(crate) select: String,
    pub(crate) up: usize,
    pub(crate) copy: String,
    pub(crate) to: Vec<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) record: Option<Record>,
}

#[derive(Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Record {
    pub(crate) select: String,
    pub(crate) under: String,
    pub(crate) create: String,
}

impl Rules {
    pub(crate) fn bundled() -> Result<Self> {
        toml::from_str(BUNDLED)
            .into_diagnostic()
            .wrap_err("The bundled rules are invalid")
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.count.is_empty() && self.propagate.is_empty()
    }

    pub(crate) fn extend(&mut self, other: Self) {
        self.count.extend(other.count);
        self.propagate.extend(other.propagate);
    }

    pub(super) fn settle(&self, root: &mut Element) -> Result<()> {
        for rule in self.propagate.values() {
            for path in Selector::parse(&rule.select)?.select(root) {
                let Some(node) = root.at(&path).cloned() else {
                    continue;
                };

                propagate(root, &path, &node, rule)?;
            }
        }

        for rule in self.count.values() {
            recount(root, rule);
        }

        Ok(())
    }
}

fn propagate(root: &mut Element, path: &[usize], node: &Element, rule: &Propagate) -> Result<()> {
    let Some(depth) = path.len().checked_sub(rule.up) else {
        bail!("{} has no ancestor {} levels up", rule.select, rule.up);
    };

    let value = root
        .at(&path[..depth])
        .and_then(|ancestor| ancestor.attribute(&rule.copy))
        .map(str::to_owned);

    let Some(value) = value else {
        bail!(
            "The ancestor of {} has no {} attribute",
            rule.select,
            rule.copy
        );
    };

    if let Some(record) = &rule.record
        && Selector::parse(&expand(&record.select, node))?
            .select(root)
            .is_empty()
    {
        let under = Selector::parse(&expand(&record.under, node))?.select(root);

        let parent = under
            .first()
            .and_then(|path| root.at_mut(path))
            .ok_or_else(|| miette!("Nowhere to record {}", rule.select))?;

        parent
            .children
            .push(Element::parse(&expand(&record.create, node))?);
    }

    for template in &rule.to {
        let expanded = expand(template, node);
        let selector = Selector::parse(&expanded)?;

        let Some(attribute) = selector.attribute() else {
            bail!("Propagation target {template} must end in an attribute");
        };

        let found = selector.select(root);

        if found.is_empty() {
            bail!("Propagation target {expanded} matched nothing");
        }

        for target in found {
            if let Some(element) = root.at_mut(&target) {
                element.set_attribute(attribute, &value);
            }
        }
    }

    Ok(())
}

fn expand(template: &str, node: &Element) -> String {
    node.attributes
        .iter()
        .fold(template.to_owned(), |expanded, (name, value)| {
            expanded.replace(&format!("{{{name}}}"), value)
        })
}

fn recount(element: &mut Element, rule: &Count) {
    if element.name == rule.element && element.attribute(&rule.attribute).is_some() {
        let count = element.children.len().to_string();
        element.set_attribute(&rule.attribute, &count);
    }

    for child in &mut element.children {
        recount(child, rule);
    }
}
