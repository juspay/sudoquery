//! Every `#[authorized]` handler, collected at link time, so the server
//! refuses to start when a handler needs a relation the model lacks.

use std::collections::{HashMap, HashSet};

use serde::Deserialize;

#[derive(Debug, Clone, Copy)]
pub struct ActionRegistry {
    pub source_file: &'static str,
    pub handler: &'static str,
    pub object_type: &'static str,
    pub relation: &'static str,
}

inventory::collect!(ActionRegistry);

impl ActionRegistry {
    pub const fn new(
        source_file: &'static str,
        handler: &'static str,
        object_type: &'static str,
        relation: &'static str,
    ) -> Self {
        Self {
            source_file,
            handler,
            object_type,
            relation,
        }
    }

    pub fn all() -> impl Iterator<Item = &'static ActionRegistry> {
        inventory::iter::<ActionRegistry>.into_iter()
    }
}

#[derive(Deserialize)]
struct Model {
    type_definitions: Vec<TypeDefinition>,
}

#[derive(Deserialize)]
struct TypeDefinition {
    r#type: String,
    #[serde(default)]
    relations: HashMap<String, serde_json::Value>,
}

pub(crate) fn model_relations(model_json: &str) -> HashMap<String, HashSet<String>> {
    let model: Model = serde_json::from_str(model_json).expect("model.json is a valid model");
    model
        .type_definitions
        .into_iter()
        .map(|t| (t.r#type, t.relations.into_keys().collect()))
        .collect()
}

pub(crate) fn missing_from_model(model_json: &str) -> Vec<String> {
    let relations = model_relations(model_json);
    ActionRegistry::all()
        .filter(|action| {
            !relations
                .get(action.object_type)
                .is_some_and(|r| r.contains(action.relation))
        })
        .map(|action| {
            format!(
                "{}#{} ({}, {})",
                action.object_type, action.relation, action.handler, action.source_file
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::authz::{client::MODEL_JSON, organization, workspace};

    fn defines(object_type: &str, relation: &str) -> bool {
        model_relations(MODEL_JSON)
            .get(object_type)
            .is_some_and(|r| r.contains(relation))
    }

    #[test]
    fn every_permission_type_is_a_model_relation() {
        for relation in organization::PERMISSIONS.iter().chain(organization::ROLES) {
            assert!(defines("organization", relation), "organization#{relation}");
        }
        for relation in workspace::PERMISSIONS.iter().chain(workspace::ROLES) {
            assert!(defines("workspace", relation), "workspace#{relation}");
        }
    }

    #[test]
    fn every_authorized_handler_is_registered_against_the_model() {
        assert!(
            ActionRegistry::all().count() > 40,
            "the #[authorized] handlers were not collected"
        );
        assert_eq!(missing_from_model(MODEL_JSON), Vec::<String>::new());
    }

    #[test]
    fn handlers_check_permissions_not_roles() {
        for action in ActionRegistry::all() {
            assert!(
                action.relation.starts_with("can_"),
                "{} checks the role {}#{}",
                action.handler,
                action.object_type,
                action.relation
            );
        }
    }
}
