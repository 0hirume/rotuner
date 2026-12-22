use crate::{
    fixture,
    tree::{self, Action, Element, Rules, Selector},
};

use super::markup::diff;

const KEY: &str = "LayoutSettings.Docking.3.edit_";

fn layout() -> Element {
    Element::parse(&fixture::text("dock/layout.xml")).expect("the fixture is valid XML")
}

fn rules() -> Rules {
    Rules::bundled().expect("the bundled rules parse")
}

fn selector(source: &str) -> Selector {
    Selector::parse(source).expect("the selector parses")
}

fn moved() -> Element {
    let mut root = layout();

    tree::apply(
        &mut root,
        &selector("/*/Panels/Panel/Panels/Panel[@ID='edit_user_Rojo*']"),
        &Action::Under {
            parent: selector("/*/Panels/Panel/Panels[Panel[@ID='propertiesWidgetPanel']]"),
            create: None,
        },
        &rules(),
    )
    .expect("the move applies");

    root
}

#[test]
fn a_moved_panel_is_captured_as_one_move() {
    let before = layout();
    let after = moved();

    let found = diff(KEY, &before, &after, &rules()).expect("the layouts compare");

    assert!(found.notes.is_empty(), "{:?}", found.notes);
    assert_eq!(found.entries.len(), 1);
    assert!(found.entries[0].under.is_some());
}

#[test]
fn captured_edits_replay_to_the_same_layout() {
    let before = layout();
    let after = moved();

    let found = diff(KEY, &before, &after, &rules()).expect("the layouts compare");
    let mut replay = before;

    for entry in &found.entries {
        let select = selector(entry.select.as_deref().expect("a select is recorded"));

        let action = entry.under.as_deref().map_or_else(
            || Action::Absent,
            |target| Action::Under {
                parent: selector(target),
                create: None,
            },
        );

        tree::apply(&mut replay, &select, &action, &rules()).expect("the entry replays");
    }

    assert_eq!(replay, after);
}

#[test]
fn an_attribute_change_is_captured_as_a_set() {
    let before = layout();
    let mut after = layout();

    tree::apply(
        &mut after,
        &selector("/*/Panels/Panel[@ID='outputWidgetPanel']/@Active"),
        &Action::Set("False".to_owned()),
        &Rules::default(),
    )
    .expect("the attribute is set");

    let found = diff(KEY, &before, &after, &rules()).expect("the layouts compare");

    assert_eq!(found.entries.len(), 1);

    assert!(
        found.entries[0]
            .select
            .as_deref()
            .is_some_and(|select| select.ends_with("/@Active"))
    );
}
