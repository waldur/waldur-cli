//! Tests for table/tsv rendering (src/output.rs), in particular of results
//! reshaped by `--jmespath`, which can have any shape.

use serde_json::json;
use waldur_cli::output::{render_table, render_tsv};

const COLUMNS: &[&str] = &["uuid", "address", "state"];

#[test]
fn scalar_result_prints_raw() {
    assert_eq!(
        render_table(&json!("203.0.113.10"), COLUMNS, true),
        "203.0.113.10\n"
    );
    assert_eq!(
        render_tsv(&json!("203.0.113.10"), COLUMNS, true),
        "203.0.113.10\n"
    );
    assert_eq!(render_table(&json!(3), COLUMNS, true), "3\n");
    assert_eq!(render_tsv(&json!(true), COLUMNS, true), "true\n");
}

#[test]
fn null_result_prints_null() {
    // e.g. `[?address=='x'] | [0]` with no match, or a missing field
    assert_eq!(render_table(&json!(null), COLUMNS, true), "null\n");
    assert_eq!(render_tsv(&json!(null), COLUMNS, true), "null\n");
}

#[test]
fn array_of_scalars_prints_one_per_line() {
    let value = json!(["u1", "u2", null, 7]);
    assert_eq!(render_table(&value, COLUMNS, true), "u1\nu2\nnull\n7\n");
    assert_eq!(render_tsv(&value, COLUMNS, true), "u1\nu2\nnull\n7\n");
}

#[test]
fn raw_lines_stay_one_per_line_in_tsv() {
    let value = json!(["a\tb", "c\nd"]);
    assert_eq!(render_tsv(&value, COLUMNS, true), "a b\nc d\n");
}

#[test]
fn mixed_array_prints_compact_json_for_non_strings() {
    let value = json!(["u1", {"a": 1}, [1, 2]]);
    assert_eq!(render_tsv(&value, COLUMNS, true), "u1\n{\"a\":1}\n[1,2]\n");
}

#[test]
fn projection_onto_some_columns_uses_its_own_keys() {
    let value = json!([{"uuid": "u1", "address": "198.51.100.23"}]);
    assert_eq!(render_tsv(&value, COLUMNS, true), "u1\t198.51.100.23\n");
    let table = render_table(&value, COLUMNS, true);
    assert!(
        table.contains("uuid") && table.contains("address"),
        "{table}"
    );
    assert!(
        !table.contains("state"),
        "no fake column for a key the result lacks:\n{table}"
    );
}

#[test]
fn projection_with_other_keys_keeps_them() {
    // `{uuid: uuid, ip: external_address}`: `uuid` matches a column, `ip` doesn't.
    let value = json!({"uuid": "u1", "ip": "203.0.113.10"});
    let table = render_table(&value, COLUMNS, true);
    assert!(
        table.contains("ip") && table.contains("203.0.113.10"),
        "{table}"
    );
    assert!(
        !table.contains("address") && !table.contains("state"),
        "{table}"
    );
    assert_eq!(render_tsv(&value, COLUMNS, true), "u1\t203.0.113.10\n");
}

#[test]
fn rows_differing_in_keys_get_every_key_once() {
    let value = json!([{"a": 1}, {"b": 2, "a": 3}]);
    assert_eq!(render_tsv(&value, COLUMNS, true), "1\t-\n3\t2\n");
}

#[test]
fn projection_onto_every_column_plus_extras_keeps_the_extras() {
    // `[].{uuid: uuid, address: address, state: state, port: port}`
    let value = json!([{"address": "198.51.100.23", "port": null, "state": "OK", "uuid": "u1"}]);
    assert_eq!(
        render_tsv(&value, COLUMNS, true),
        "198.51.100.23\t-\tOK\tu1\n"
    );
    let table = render_table(&value, COLUMNS, true);
    assert!(table.contains("port"), "{table}");
}

#[test]
fn projection_onto_exactly_the_columns_keeps_their_order() {
    let value = json!([{"address": "198.51.100.23", "state": "OK", "uuid": "u1"}]);
    assert_eq!(render_tsv(&value, COLUMNS, true), "u1\t198.51.100.23\tOK\n");
}

#[test]
fn filtered_whole_resources_keep_the_resource_columns() {
    // `[?state=='OK']` leaves whole resources, which `query::apply` marks
    // as such, so they're rendered like an unreshaped list.
    let fetched = json!([
        {"uuid": "u1", "address": "198.51.100.23", "state": "OK", "port": null, "name": "x"},
        {"uuid": "u2", "address": "198.51.100.24", "state": "ERRED", "port": null, "name": "y"}
    ]);
    waldur_cli::query::take_reshaped();
    let value = waldur_cli::query::apply(fetched, "[?state=='OK']").unwrap();
    assert_eq!(
        waldur_cli::query::take_reshaped(),
        Some(waldur_cli::query::Reshaped::WholeObjects)
    );
    assert_eq!(
        render_tsv(&value, COLUMNS, false),
        "u1\t198.51.100.23\tOK\n"
    );
}

#[test]
fn reshaped_empty_list_keeps_the_header() {
    let table = render_table(&json!([]), COLUMNS, true);
    assert!(
        table.contains("uuid") && table.ends_with("(no results)\n"),
        "{table}"
    );
    assert_eq!(render_tsv(&json!([]), COLUMNS, true), "");
}

#[test]
fn without_jmespath_resources_render_by_their_columns() {
    let value = json!([{"uuid": "u1", "address": "198.51.100.23", "state": "OK", "port": null}]);
    assert_eq!(
        render_tsv(&value, COLUMNS, false),
        "u1\t198.51.100.23\tOK\n"
    );

    // A field the server left out is still a column, shown as `-`.
    let partial = json!({"uuid": "u1", "address": null});
    assert_eq!(render_tsv(&partial, COLUMNS, false), "u1\t-\t-\n");

    let table = render_table(&json!([]), COLUMNS, false);
    assert!(table.ends_with("(no results)\n"), "{table}");
}

#[test]
fn without_jmespath_an_action_body_shows_its_own_fields() {
    let body = json!({"status": "attaching was scheduled"});
    assert_eq!(
        render_tsv(&body, COLUMNS, false),
        "attaching was scheduled\n"
    );
}
