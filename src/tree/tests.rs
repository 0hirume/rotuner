use crate::fixture;

use super::{Action, Element, Rules, Selector, apply};

const ROJO: &str = "edit_user_Rojo.rbxm_Rojo 7.8.1";

fn layout() -> Element {
    Element::parse(&fixture::text("dock/layout.xml")).expect("the fixture is valid XML")
}

fn rules() -> Rules {
    Rules::bundled().expect("the bundled rules parse")
}

fn selector(source: &str) -> Selector {
    Selector::parse(source).expect("the selector parses")
}

fn only<'root>(root: &'root Element, source: &str) -> &'root Element {
    let found = selector(source).select(root);
    assert_eq!(found.len(), 1, "{source} should match one element");

    root.at(&found[0]).expect("the path resolves")
}

fn group_panel<'root>(root: &'root Element, member: &str) -> &'root Element {
    only(
        root,
        &format!("/*/Panels/Panel[Panels/Panel[@ID='{member}']]"),
    )
}

fn member_ids(group: &Element) -> Vec<&str> {
    group
        .children
        .iter()
        .find(|child| child.name == "Panels")
        .expect("a group holds its members")
        .children
        .iter()
        .filter_map(|member| member.attribute("ID"))
        .collect()
}

fn count(group: &Element) -> usize {
    group
        .children
        .iter()
        .find(|child| child.name == "Panels")
        .and_then(|panels| panels.attribute("Count"))
        .expect("a group records its member count")
        .parse()
        .expect("the count is a number")
}

fn move_rojo(root: &mut Element, anchor: &str) -> bool {
    apply(
        root,
        &selector("/*/Panels/Panel/Panels/Panel[@ID='edit_user_Rojo*']"),
        &Action::Under {
            parent: selector(&format!("/*/Panels/Panel/Panels[Panel[@ID='{anchor}']]")),
            create: None,
        },
        &rules(),
    )
    .expect("the move applies")
}

#[test]
fn moving_a_panel_updates_counts_and_docking_records() {
    let mut root = layout();
    let viewport = group_panel(&root, "ideDocDocumentPanel").clone();
    assert!(member_ids(&viewport).contains(&ROJO));

    assert!(move_rojo(&mut root, "propertiesWidgetPanel"));

    let viewport = group_panel(&root, "ideDocDocumentPanel");
    assert!(!member_ids(viewport).contains(&ROJO));
    assert_eq!(count(viewport), member_ids(viewport).len());

    let properties = group_panel(&root, "propertiesWidgetPanel");
    assert!(member_ids(properties).contains(&ROJO));
    assert_eq!(count(properties), member_ids(properties).len());

    let group = properties.attribute("ID").expect("a group has an ID");

    for record in ["DockingLayout", "LastLayout"] {
        let found = only(
            &root,
            &format!("/*/Panels/Panel[@ID='{ROJO}']/Layouts/{record}"),
        );

        assert_eq!(found.attribute("ID"), Some(group));
    }
}

#[test]
fn moving_into_the_current_group_changes_nothing() {
    let mut root = layout();
    let before = root.clone();

    assert!(!move_rojo(&mut root, "ideDocDocumentPanel"));
    assert_eq!(root, before);
}

#[test]
fn moving_there_and_back_restores_the_group_membership() {
    let mut root = layout();

    let original = member_ids(group_panel(&root, "ideDocDocumentPanel"))
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();

    move_rojo(&mut root, "propertiesWidgetPanel");
    move_rojo(&mut root, "ideDocDocumentPanel");

    let restored = member_ids(group_panel(&root, "ideDocDocumentPanel"));
    assert_eq!(restored.len(), original.len());

    for identifier in &original {
        assert!(restored.contains(&identifier.as_str()));
    }
}

#[test]
fn a_selector_that_matches_nothing_is_an_error() {
    let mut root = layout();

    let error = apply(
        &mut root,
        &selector("//Panel[@ID='absent']/@Active"),
        &Action::Set("False".to_owned()),
        &rules(),
    )
    .expect_err("nothing matches");

    assert!(error.to_string().contains("matched nothing"));
}

#[test]
fn a_move_needs_exactly_one_target() {
    let mut root = layout();

    let error = apply(
        &mut root,
        &selector("/*/Panels/Panel/Panels/Panel[@ID='edit_user_Rojo*']"),
        &Action::Under {
            parent: selector("/*/Panels/Panel/Panels"),
            create: None,
        },
        &rules(),
    )
    .expect_err("several targets match");

    assert!(error.to_string().contains("exactly one"));
}

#[test]
fn setting_an_attribute_changes_it_on_every_match() {
    let mut root = layout();

    let changed = apply(
        &mut root,
        &selector("/*/Panels/Panel[@ID='outputWidgetPanel']/@Active"),
        &Action::Set("False".to_owned()),
        &rules(),
    )
    .expect("the attribute is set");

    assert!(changed);

    assert_eq!(
        only(&root, "/*/Panels/Panel[@ID='outputWidgetPanel']").attribute("Active"),
        Some("False")
    );
}

#[test]
fn removing_a_member_recounts_its_group() {
    let mut root = layout();
    let members = member_ids(group_panel(&root, "ideDocDocumentPanel")).len();

    apply(
        &mut root,
        &selector("/*/Panels/Panel/Panels/Panel[@ID='edit_user_Rojo*']"),
        &Action::Absent,
        &rules(),
    )
    .expect("the member is removed");

    let viewport = group_panel(&root, "ideDocDocumentPanel");
    assert_eq!(member_ids(viewport).len(), members - 1);
    assert_eq!(count(viewport), members - 1);
}

#[test]
fn wildcards_match_inside_attribute_values() {
    let root = layout();

    assert_eq!(selector("//Panel[@ID='*Rojo*']").select(&root).len(), 2);

    assert_eq!(
        selector("//Panel[@ID='Rojo*']").select(&root),
        Vec::<Vec<usize>>::new()
    );
}

#[test]
fn negated_predicates_exclude_elements_with_that_child() {
    let root = layout();

    let definitions = selector("//Panel[@ID='*Rojo*'][Layouts]").select(&root);
    let members = selector("//Panel[@ID='*Rojo*'][!Layouts]").select(&root);

    assert_eq!(definitions.len(), 1);
    assert_eq!(members.len(), 1);
}

#[test]
fn malformed_selectors_are_rejected() {
    for source in [
        "",
        "Panel",
        "//Panel[",
        "/Panel/@a/b",
        "/Panel[@ID=x]",
        "//",
    ] {
        assert!(Selector::parse(source).is_err(), "{source:?} should fail");
    }
}

#[test]
fn rendering_and_parsing_round_trip() {
    let root = layout();

    assert_eq!(
        Element::parse(&root.render()).expect("rendered XML parses"),
        root
    );
}

#[test]
fn xml_text_is_refused_so_nothing_is_silently_lost() {
    Element::parse("<a>text</a>").expect_err("text is refused");
    Element::parse("<a><!-- note --></a>").expect_err("comments are refused");
    Element::parse("<a/><b/>").expect_err("two roots are refused");
}

fn default_layout() -> Element {
    Element::parse(&fixture::text("dock/default.xml")).expect("the fixture is valid XML")
}

fn container<'root>(root: &'root Element, id: &str) -> &'root Element {
    only(root, &format!("/*/Panels/Panel[@ID='{id}']"))
}

fn place_output(root: &mut Element, group: &str) -> bool {
    apply(
        root,
        &selector("/*/Panels/Panel/Panels/Panel[@ID='outputWidgetPanel']"),
        &Action::Under {
            parent: selector(&format!("/*/Panels/Panel[@ID='{group}']/Panels")),
            create: Some(
                Element::parse(r#"<Panel ID="outputWidgetPanel"/>"#).expect("the fragment parses"),
            ),
        },
        &rules(),
    )
    .expect("the placement applies")
}

#[test]
fn placing_a_missing_panel_creates_it_and_records_its_group() {
    let mut root = default_layout();

    assert!(place_output(&mut root, "Layout19"));

    let group = container(&root, "Layout19");
    assert_eq!(member_ids(group), ["outputWidgetPanel"]);
    assert_eq!(count(group), 1);

    let record = only(
        &root,
        "/*/Panels/Panel[@ID='outputWidgetPanel']/Layouts/DockingLayout",
    );

    assert_eq!(record.attribute("ID"), Some("Layout19"));

    let settled = root.clone();

    assert!(!place_output(&mut root, "Layout19"));
    assert_eq!(root, settled);
}

#[test]
fn placing_a_panel_that_exists_elsewhere_moves_it_instead_of_adding_a_copy() {
    let mut root = layout();

    assert!(place_output(&mut root, "Layout24"));

    let found = selector("/*/Panels/Panel/Panels/Panel[@ID='outputWidgetPanel']").select(&root);
    assert_eq!(found.len(), 1);

    assert_eq!(
        member_ids(container(&root, "Layout24")),
        ["outputWidgetPanel"]
    );
}

fn declare(root: &mut Element) {
    let leaf = "/*/Panels/Panel/Panels/Panel";

    let placements = [
        (
            "rplg_sabuiltin_ExplorerPlugin.rbxm_ExplorerPlugin",
            "/*/Panels/Panel[@ID='Layout5']/Panels",
        ),
        (
            "outputWidgetPanel",
            "/*/Panels/Panel[@ID='Layout19']/Panels",
        ),
        (
            "edit_user_Rojo.rbxm_Rojo 7.8.1",
            "/*/Panels/Panel/Panels[Panel[@ID='ideDocDocumentPanel']]",
        ),
    ];

    for (id, parent) in placements {
        apply(
            root,
            &selector(&format!("{leaf}[@ID='{id}']")),
            &Action::Under {
                parent: selector(parent),
                create: Some(
                    Element::parse(&format!(r#"<Panel ID="{id}"/>"#)).expect("the fragment parses"),
                ),
            },
            &rules(),
        )
        .expect("the placement applies");
    }

    for id in ["edit_builtin_Toolbox*", "edit_builtin_TerrainEditor*"] {
        apply(
            root,
            &selector(&format!("{leaf}[@ID='{id}']")),
            &Action::Absent,
            &rules(),
        )
        .expect("the removal applies");
    }
}

fn members(group: &Element) -> Vec<String> {
    member_ids(group).into_iter().map(str::to_owned).collect()
}

#[test]
fn declared_panels_end_up_in_the_same_places_from_any_starting_layout() {
    let mut fresh = default_layout();
    let mut lived_in = layout();

    declare(&mut fresh);
    declare(&mut lived_in);

    for id in ["Layout5", "Layout19"] {
        assert_eq!(
            members(container(&fresh, id)),
            members(container(&lived_in, id)),
            "{id}"
        );
    }

    assert_eq!(
        members(group_panel(&fresh, "ideDocDocumentPanel")),
        members(group_panel(&lived_in, "ideDocDocumentPanel")),
    );
}

#[test]
fn removing_a_node_that_is_already_gone_changes_nothing() {
    let mut root = default_layout();
    let before = root.clone();

    let changed = apply(
        &mut root,
        &selector("//Panel[@ID='NoSuchPanel']"),
        &Action::Absent,
        &rules(),
    )
    .expect("removing nothing succeeds");

    assert!(!changed);
    assert_eq!(root, before);
}
