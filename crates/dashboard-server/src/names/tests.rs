use super::*;

#[test]
fn valid_names_become_ids_unchanged() {
    for name in ["acme", "acme-corp", "web-shop-2", "abc"] {
        assert_eq!(parse_org_name(name).map(String::from).as_deref(), Ok(name));
        assert_eq!(
            parse_workspace_name(name, "default")
                .map(String::from)
                .as_deref(),
            Ok(name)
        );
    }
}

#[test]
fn names_are_not_rewritten_into_slugs() {
    for name in [
        "Acme Corp",
        "acme corp",
        " acme",
        "acme ",
        "ACME",
        "café",
        "ab",
        "9lives",
    ] {
        assert_eq!(parse_org_name(name), Err(Unavailable::Invalid), "{name:?}");
        assert_eq!(
            parse_workspace_name(name, "default"),
            Err(Unavailable::Invalid),
            "{name:?}"
        );
    }
}

#[test]
fn clickhouse_names_are_reserved() {
    for name in ["default", "system"] {
        assert_eq!(parse_org_name(name), Err(Unavailable::Reserved));
        assert_eq!(
            parse_workspace_name(name, "ch-admin"),
            Err(Unavailable::Reserved)
        );
    }
}

#[test]
fn the_clickhouse_admin_user_is_reserved_for_workspaces() {
    assert_eq!(
        parse_workspace_name("ch-admin", "ch-admin"),
        Err(Unavailable::Reserved)
    );
    // Orgs get no ClickHouse user, so the name stays usable for them.
    assert!(parse_org_name("ch-admin").is_ok());
}

#[test]
fn messages_name_the_kind_and_the_name() {
    assert_eq!(
        Unavailable::Taken.message(Kind::Workspace, "shop"),
        "The workspace name \"shop\" is already taken"
    );
    assert_eq!(
        Unavailable::Reserved.message(Kind::Organization, "system"),
        "\"system\" is reserved; choose another organization name"
    );
    assert!(
        Unavailable::Invalid
            .message(Kind::Organization, "x")
            .starts_with("Organization names must be 3-30 characters")
    );
}

#[test]
fn availability_serializes_reason_only_when_unavailable() {
    let ok = serde_json::to_value(Availability::available("shop".into())).unwrap();
    assert_eq!(ok, serde_json::json!({ "name": "shop", "available": true }));

    let taken = serde_json::to_value(Availability::unavailable(
        Kind::Workspace,
        "shop".into(),
        Unavailable::Taken,
    ))
    .unwrap();
    assert_eq!(taken["available"], false);
    assert_eq!(taken["reason"], "taken");
    assert_eq!(
        taken["message"],
        "The workspace name \"shop\" is already taken"
    );
}
