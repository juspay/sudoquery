use super::*;

#[test]
fn valid_ids_pass_unchanged() {
    for id in ["acme", "acme-corp", "web-shop-2", "abc"] {
        assert_eq!(parse_org_id(id).map(String::from).as_deref(), Ok(id));
        assert_eq!(
            parse_workspace_id(id, "default")
                .map(String::from)
                .as_deref(),
            Ok(id)
        );
    }
}

#[test]
fn ids_are_not_rewritten_into_slugs() {
    for id in [
        "Acme Corp",
        "acme corp",
        " acme",
        "acme ",
        "ACME",
        "café",
        "ab",
        "9lives",
    ] {
        assert_eq!(parse_org_id(id), Err(Unavailable::Invalid), "{id:?}");
        assert_eq!(
            parse_workspace_id(id, "default"),
            Err(Unavailable::Invalid),
            "{id:?}"
        );
    }
}

#[test]
fn clickhouse_names_are_reserved_ids() {
    for id in ["default", "system"] {
        assert_eq!(parse_org_id(id), Err(Unavailable::Reserved));
        assert_eq!(
            parse_workspace_id(id, "ch-admin"),
            Err(Unavailable::Reserved)
        );
    }
}

#[test]
fn the_clickhouse_admin_user_is_reserved_for_workspaces() {
    assert_eq!(
        parse_workspace_id("ch-admin", "ch-admin"),
        Err(Unavailable::Reserved)
    );
    // Orgs get no ClickHouse user, so the id stays usable for them.
    assert!(parse_org_id("ch-admin").is_ok());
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
    assert_eq!(ok, serde_json::json!({ "id": "shop", "available": true }));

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
