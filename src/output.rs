//! Shared rendering used by every generated command in `src/commands/`.

use anyhow::Result;
use comfy_table::{presets::UTF8_FULL, Table};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum OutputFormat {
    /// Human-readable table (default).
    Table,
    /// Machine-readable JSON, for scripted/agent use.
    Json,
    /// Tab-separated values, one row per line, no header -- for shell loops
    /// (`while IFS=$'\t' read -r ...`) and `cut`/`awk` pipelines.
    Tsv,
    /// TOON (Token-Oriented Object Notation, https://toonformat.dev):
    /// full/lossless like json, but far fewer tokens for uniform arrays of
    /// objects -- field names are declared once in a header instead of
    /// repeated per row. Unlike table/tsv this is NOT limited to `columns`;
    /// it serializes the complete result.
    Toon,
    /// Newline-delimited JSON: one compact JSON object per line, like json
    /// but streamed. On `list`, results are printed as each page arrives
    /// instead of buffering the complete result set first -- lower memory,
    /// and a consumer (`jq`, a pipe, an agent) can start processing before
    /// the fetch finishes. Falls back to buffer-then-print (still one
    /// object per line) when combined with `--jmespath`, which needs the
    /// complete result to reshape.
    Ndjson,
}

/// Print a single object or a list of objects, either as a table (using
/// `columns` to pick and order fields), pretty JSON, or TOON.
///
/// Works generically on anything `Serialize`: `list` calls return a JSON
/// array, `get`/`create`/`update` a bare object. We convert to
/// `serde_json::Value` first and branch on whether it's an array, rather
/// than requiring callers to know which shape their particular verb returns.
///
/// A result reshaped by `--jmespath` into something other than whole
/// resources (see [`crate::query::apply`]) no longer has the resource's
/// shape, so table/tsv render it by its own: see [`render_table`].
pub fn print_result<T: Serialize>(value: &T, columns: &[&str], format: OutputFormat) -> Result<()> {
    let own_shape = crate::query::take_reshaped() == Some(crate::query::Reshaped::NewShape);
    let json = serde_json::to_value(value)?;
    match format {
        OutputFormat::Json => println!("{}", serde_json::to_string_pretty(&json)?),
        OutputFormat::Table => print!("{}", render_table(&json, columns, own_shape)),
        OutputFormat::Tsv => print!("{}", render_tsv(&json, columns, own_shape)),
        // Full result, not just `columns` -- table/tsv are deliberately
        // curated for human/shell scanning, but toon (like json) is meant
        // to be a complete, lossless representation an agent can rely on.
        OutputFormat::Toon => println!("{}", serde_toon::to_string(&json)?),
        // Reached for get/create/update/delete (a single object -- one
        // line), and for `list --jmespath` (the streaming fast path in
        // codegen only applies without --jmespath, since a JMESPath
        // expression can reshape/aggregate across the whole array and so
        // needs it fully fetched first). Either way, `list`'s own
        // buffer-then-stream call site never reaches this arm.
        OutputFormat::Ndjson => match &json {
            serde_json::Value::Array(items) => {
                for item in items {
                    if !print_ndjson_line(item)? {
                        break; // downstream reader (e.g. `| head`) hung up
                    }
                }
            }
            other => {
                print_ndjson_line(other)?;
            }
        },
    }
    Ok(())
}

/// Prints one compact-JSON NDJSON line to stdout. Returns `Ok(false)`
/// (not an error) if the downstream reader has closed the pipe (e.g.
/// `| head`), so callers -- especially the page-at-a-time streaming loop
/// in `pagination::fetch_all_streaming` -- know to stop producing more
/// output (and, for streaming, stop fetching further pages nobody will
/// read) instead of panicking on the next `println!`.
pub fn print_ndjson_line(value: &serde_json::Value) -> Result<bool> {
    use std::io::Write;
    let line = serde_json::to_string(value)?;
    match writeln!(std::io::stdout(), "{line}") {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// Prints the request a mutating command *would* send under `--dry-run`,
/// instead of sending it. Respects `--format` so an agent parsing structured
/// output gets a structured preview: json/toon emit a
/// `{dry_run, method, path, body}` object; table/tsv print a human line (plus
/// the pretty body under table). Goes to stdout -- a dry run is a successful,
/// non-destructive outcome.
pub fn print_dry_run(
    method: &str,
    path: &str,
    body: Option<&str>,
    format: OutputFormat,
) -> Result<()> {
    // Parse the body so structured output nests it as JSON rather than a
    // string; fall back to null if it's absent (delete) or somehow not JSON.
    let body_value = match body {
        Some(b) => serde_json::from_str(b).unwrap_or(serde_json::Value::Null),
        None => serde_json::Value::Null,
    };
    match format {
        OutputFormat::Json => {
            let obj = serde_json::json!({
                "dry_run": true, "method": method, "path": path, "body": body_value,
            });
            println!("{}", serde_json::to_string_pretty(&obj)?);
        }
        OutputFormat::Toon => {
            let obj = serde_json::json!({
                "dry_run": true, "method": method, "path": path, "body": body_value,
            });
            println!("{}", serde_toon::to_string(&obj)?);
        }
        OutputFormat::Ndjson => {
            let obj = serde_json::json!({
                "dry_run": true, "method": method, "path": path, "body": body_value,
            });
            print_ndjson_line(&obj)?;
        }
        OutputFormat::Table => {
            println!("DRY RUN -- would send: {method} {path}");
            if !body_value.is_null() {
                println!("{}", serde_json::to_string_pretty(&body_value)?);
            }
        }
        OutputFormat::Tsv => println!("dry_run\t{method}\t{path}"),
    }
    Ok(())
}

/// The columns to render `json` with. Normally the resource's own `columns`,
/// but most actions answer with a body of their own, such as
/// `{"status": "attaching was scheduled"}`, which has none of the resource's
/// fields. Rendering that through `columns` would print a row of dashes and
/// hide the message, so a single object that has none of `columns` is shown
/// by its own fields instead.
fn effective_columns<'a>(json: &'a serde_json::Value, columns: &[&'a str]) -> Vec<&'a str> {
    if let serde_json::Value::Object(object) = json {
        if !object.is_empty() && !columns.iter().any(|col| object.contains_key(*col)) {
            return object.keys().map(String::as_str).collect();
        }
    }
    columns.to_vec()
}

/// What table/tsv output shows for a result.
enum Layout<'a> {
    /// One row per object, one column per key.
    Rows {
        columns: Vec<&'a str>,
        rows: Vec<&'a serde_json::Value>,
    },
    /// Not row-shaped (a scalar, or an array holding anything but objects):
    /// one line per value, strings unquoted and anything else as compact
    /// JSON, as `jq -r` prints them.
    Lines(Vec<String>),
}

/// Lays `json` out for table/tsv. Unless `own_shape`, `json` is the
/// resource (or a list of them, or an action's own body) and is shown by
/// [`effective_columns`]. With `own_shape` -- a `--jmespath` result that is
/// no longer made of whole resources, see [`crate::query::Reshaped`] -- it
/// is shown by its own: scalars and arrays of scalars as plain lines, and
/// objects by their own keys.
fn layout<'a>(json: &'a serde_json::Value, columns: &[&'a str], own_shape: bool) -> Layout<'a> {
    use serde_json::Value;
    let rows: Vec<&Value> = match json {
        Value::Array(items) => items.iter().collect(),
        Value::Null if !own_shape => Vec::new(),
        other => vec![other],
    };
    if !own_shape {
        return Layout::Rows {
            columns: effective_columns(json, columns),
            rows,
        };
    }
    let all_objects = rows
        .iter()
        .all(|row| matches!(row, Value::Object(o) if !o.is_empty()));
    if !all_objects {
        return Layout::Lines(rows.iter().map(|value| raw_text(value)).collect());
    }
    // Keys in order of first appearance, across every row.
    let mut own: Vec<&str> = Vec::new();
    for row in &rows {
        for key in row.as_object().into_iter().flat_map(|o| o.keys()) {
            if !own.contains(&key.as_str()) {
                own.push(key);
            }
        }
    }
    // JMESPath returns an object's keys sorted; a projection onto exactly
    // the resource's columns shows them in the resource's order instead. An
    // empty list has no keys of its own, so it keeps the columns' header.
    let same_keys = own.len() == columns.len() && columns.iter().all(|c| own.contains(c));
    let columns = if same_keys || own.is_empty() {
        columns.to_vec()
    } else {
        own
    };
    Layout::Rows { columns, rows }
}

fn raw_text(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Renders `json` as tab-separated rows (or plain lines, see [`Layout`]),
/// each ending in a newline. `own_shape` renders `json` by its own shape
/// rather than the resource's `columns`.
pub fn render_tsv(json: &serde_json::Value, columns: &[&str], own_shape: bool) -> String {
    let mut out = String::new();
    match layout(json, columns, own_shape) {
        Layout::Lines(lines) => {
            for line in lines {
                out += &tsv_escape(&line);
                out.push('\n');
            }
        }
        Layout::Rows { columns, rows } => {
            for row in &rows {
                let cells: Vec<String> = columns
                    .iter()
                    .map(|col| tsv_escape(&cell_text(row, col)))
                    .collect();
                out += &cells.join("\t");
                out.push('\n');
            }
        }
    }
    out
}

/// A tab or newline inside a cell would corrupt TSV's one-row-per-line,
/// tab-delimited structure -- there's no standard escaping/quoting
/// mechanism the way CSV has, so replace with spaces rather than emit
/// output a naive line-based parser would misread.
fn tsv_escape(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

/// Renders `json` as a table (or plain lines, see [`Layout`]), ending in a
/// newline. `own_shape` renders `json` by its own shape rather than the
/// resource's `columns`.
pub fn render_table(json: &serde_json::Value, columns: &[&str], own_shape: bool) -> String {
    let (columns, rows) = match layout(json, columns, own_shape) {
        Layout::Lines(lines) => return lines.iter().map(|line| format!("{line}\n")).collect(),
        Layout::Rows { columns, rows } => (columns, rows),
    };

    let mut table = Table::new();
    table.load_preset(UTF8_FULL);
    table.set_header(&columns);

    for row in &rows {
        let cells: Vec<String> = columns.iter().map(|col| cell_text(row, col)).collect();
        table.add_row(cells);
    }

    let mut out = format!("{table}\n");
    if rows.is_empty() {
        out += "(no results)\n";
    }
    out
}

fn cell_text(row: &serde_json::Value, column: &str) -> String {
    match row.get(column) {
        None | Some(serde_json::Value::Null) => "-".to_string(),
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::effective_columns;
    use serde_json::json;

    const COLUMNS: &[&str] = &["uuid", "address", "state"];

    #[test]
    fn action_status_body_is_shown_by_its_own_fields() {
        let body = json!({"status": "attaching was scheduled"});
        assert_eq!(effective_columns(&body, COLUMNS), vec!["status"]);
    }

    #[test]
    fn resource_keeps_its_columns() {
        let resource =
            json!({"uuid": "u1", "address": "203.0.113.10", "state": "OK", "port": null});
        assert_eq!(effective_columns(&resource, COLUMNS), COLUMNS.to_vec());
    }

    #[test]
    fn resource_with_some_columns_null_keeps_its_columns() {
        // A resource fetched with --fields, or with empty fields, is still the resource.
        let resource = json!({"uuid": "u1", "address": null});
        assert_eq!(effective_columns(&resource, COLUMNS), COLUMNS.to_vec());
    }

    #[test]
    fn lists_keep_the_columns_even_when_empty() {
        assert_eq!(effective_columns(&json!([]), COLUMNS), COLUMNS.to_vec());
        let list = json!([{"status": "x"}]);
        assert_eq!(effective_columns(&list, COLUMNS), COLUMNS.to_vec());
    }

    #[test]
    fn empty_object_and_null_keep_the_columns() {
        assert_eq!(effective_columns(&json!({}), COLUMNS), COLUMNS.to_vec());
        assert_eq!(effective_columns(&json!(null), COLUMNS), COLUMNS.to_vec());
    }
}
