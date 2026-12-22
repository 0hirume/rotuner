use miette::{Result, bail, miette};

use super::{element::Element, rules::Rules, selector::Selector};

pub(crate) enum Action {
    Set(String),
    Absent,

    Under {
        parent: Selector,
        create: Option<Element>,
    },
}

pub(crate) fn apply(
    root: &mut Element,
    selector: &Selector,
    action: &Action,
    rules: &Rules,
) -> Result<bool> {
    let before = root.clone();
    let paths = selector.select(root);

    match action {
        Action::Absent => remove(root, selector, paths)?,

        Action::Under {
            parent,
            create: Some(element),
        } if paths.is_empty() => create(root, parent, element)?,

        _ if paths.is_empty() => return Err(miette!("The selector matched nothing")),

        Action::Set(value) => {
            let attribute = selector
                .attribute()
                .ok_or_else(|| miette!("Setting a value needs a selector ending in /@attribute"))?;

            for path in &paths {
                if let Some(element) = root.at_mut(path) {
                    element.set_attribute(attribute, value);
                }
            }
        }

        Action::Under { parent, .. } => {
            if selector.attribute().is_some() || parent.attribute().is_some() {
                bail!("Placing applies to elements, not attributes");
            }

            relocate(root, paths, parent)?;
        }
    }

    rules.settle(root)?;

    Ok(*root != before)
}

fn remove(root: &mut Element, selector: &Selector, mut paths: Vec<Vec<usize>>) -> Result<()> {
    if let Some(attribute) = selector.attribute() {
        for path in &paths {
            if let Some(element) = root.at_mut(path) {
                element.remove_attribute(attribute);
            }
        }

        return Ok(());
    }

    paths.sort_by(|left, right| right.cmp(left));

    for path in paths {
        let Some((index, parent)) = path.split_last() else {
            bail!("The root element cannot be removed");
        };

        if let Some(parent) = root.at_mut(parent)
            && *index < parent.children.len()
        {
            parent.children.remove(*index);
        }
    }

    Ok(())
}

fn create(root: &mut Element, parent: &Selector, element: &Element) -> Result<()> {
    if parent.attribute().is_some() {
        bail!("Placing applies to elements, not attributes");
    }

    let mut parents = parent.select(root);

    let (Some(path), None) = (parents.pop(), parents.first()) else {
        bail!("The under target must match exactly one element");
    };

    let container = root
        .at_mut(&path)
        .ok_or_else(|| miette!("The under target no longer exists"))?;

    container.children.push(element.clone());

    Ok(())
}

fn relocate(root: &mut Element, mut sources: Vec<Vec<usize>>, target: &Selector) -> Result<()> {
    let mut targets = target.select(root);

    let (Some(mut destination), None) = (targets.pop(), targets.first()) else {
        bail!("The move target must match exactly one element");
    };

    if sources.iter().any(|source| destination.starts_with(source)) {
        bail!("An element cannot move into itself");
    }

    sources
        .retain(|source| source.split_last().map(|(_, parent)| parent) != Some(&destination[..]));

    let mut detached = Vec::new();

    for source in sources.iter().rev() {
        let Some((index, parent)) = source.split_last() else {
            bail!("The root element cannot be moved");
        };

        let element = root
            .at_mut(parent)
            .map(|parent| parent.children.remove(*index))
            .ok_or_else(|| miette!("The element to move no longer exists"))?;

        detached.push(element);

        let depth = source.len() - 1;

        if destination.len() > depth
            && destination[..depth] == source[..depth]
            && *index < destination[depth]
        {
            destination[depth] -= 1;
        }
    }

    detached.reverse();

    let container = root
        .at_mut(&destination)
        .ok_or_else(|| miette!("The move target no longer exists"))?;

    container.children.extend(detached);

    Ok(())
}
