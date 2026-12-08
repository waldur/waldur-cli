//! Tests for `--jmespath` client-side reshaping (src/query.rs).

use serde_json::json;
use waldur_cli::query::{apply, evaluate, take_reshaped, Reshaped};

#[test]
fn projects_a_field_across_an_array() {
    let value = json!([
        {"name": "Acme", "uuid": "1"},
        {"name": "Beta", "uuid": "2"},
    ]);
    let result = apply(value, "[].name").unwrap();
    assert_eq!(result, json!(["Acme", "Beta"]));
}

#[test]
fn filters_with_a_predicate() {
    let value = json!([
        {"name": "Acme", "blocked": true},
        {"name": "Beta", "blocked": false},
    ]);
    let result = apply(value, "[?blocked==`true`].name").unwrap();
    assert_eq!(result, json!(["Acme"]));
}

#[test]
fn reshapes_into_an_object_projection() {
    let value = json!([{"name": "Acme", "state": "OK", "extra": "ignored"}]);
    let result = apply(value, "[].{n: name, s: state}").unwrap();
    assert_eq!(result, json!([{"n": "Acme", "s": "OK"}]));
}

#[test]
fn indexes_a_single_element() {
    let value = json!([{"name": "Acme"}, {"name": "Beta"}]);
    let result = apply(value, "[0]").unwrap();
    assert_eq!(result, json!({"name": "Acme"}));
}

#[test]
fn invalid_expression_is_a_clear_error() {
    let value = json!([]);
    let err = apply(value, "[").unwrap_err();
    assert!(err.to_string().contains("invalid --jmespath expression"));
}

#[test]
fn nonexistent_field_yields_null_not_error() {
    // JMESPath semantics: a missing field projects to null, not a hard error --
    // matches AWS CLI's --query behavior.
    let value = json!({"name": "Acme"});
    let result = apply(value, "nope").unwrap();
    assert_eq!(result, serde_json::Value::Null);
}

#[test]
fn apply_marks_the_result_once() {
    take_reshaped();
    apply(json!({"name": "Acme"}), "name").unwrap();
    assert_eq!(take_reshaped(), Some(Reshaped::NewShape));
    assert_eq!(take_reshaped(), None, "taking the mark clears it");
}

fn resources() -> serde_json::Value {
    json!([
        {"uuid": "u1", "name": "a", "state": "OK", "size": 10, "ratio": 0.5,
         "port": {"url": "p1", "ips": [1, 2]}},
        {"uuid": "u2", "name": "b", "state": "ERRED", "size": 20, "ratio": 1.5, "port": null},
    ])
}

#[test]
fn filters_slices_and_indexes_over_whole_objects_keep_their_shape() {
    for expr in [
        "[?state=='OK']",
        "[:1]",
        "sort_by(@, &name)",
        "[0]",
        "[]",
        "[?state=='x']",
    ] {
        take_reshaped();
        apply(resources(), expr).unwrap();
        assert_eq!(take_reshaped(), Some(Reshaped::WholeObjects), "{expr}");
    }
    // get: the object itself
    take_reshaped();
    apply(json!({"uuid": "u1", "size": 3}), "@").unwrap();
    assert_eq!(take_reshaped(), Some(Reshaped::WholeObjects));
}

#[test]
fn projections_and_scalars_are_a_new_shape() {
    for expr in [
        "[].{uuid: uuid, name: name, state: state, port: port}",
        "[].{uuid: uuid}",
        "[].uuid",
        "[0].uuid",
        "length(@)",
        "[0].port",
    ] {
        take_reshaped();
        apply(resources(), expr).unwrap();
        assert_eq!(take_reshaped(), Some(Reshaped::NewShape), "{expr}");
    }
}

#[test]
fn evaluate_does_not_mark_the_result_as_reshaped() {
    take_reshaped();
    // `wait` evaluates its condition, then prints the unreshaped object.
    let result = evaluate(json!({"state": "OK"}), "state=='OK'").unwrap();
    assert_eq!(result, json!(true));
    assert_eq!(take_reshaped(), None);
}

#[test]
fn evaluation_errors_name_the_flag() {
    let err = evaluate(json!({"a": 1}), "abs(a, a)").unwrap_err();
    assert!(err.to_string().contains("--jmespath"), "{err}");
}
