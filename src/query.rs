//! Hand-written: `--jmespath` client-side output projection via JMESPath
//! (like AWS CLI's `--query`), applied to a command's already-fetched result
//! before rendering. Distinct from server-side `--filter`: `--filter`
//! reduces what's fetched (fewer requests, less data over the wire);
//! `--jmespath` reshapes/narrows what's already been fetched (e.g. `[].name`,
//! or `[?blocked==\`true\`]`), for scripting or trimming agent context.

use anyhow::{Context, Result};
use std::cell::Cell;
use std::collections::HashSet;

/// What [`apply`] made of a result, for `output::print_result` to render.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reshaped {
    /// Only whole, unchanged elements of the input -- what a filter, slice,
    /// sort or index over the fetched objects leaves -- so the resource's
    /// columns still describe it.
    WholeObjects,
    /// Anything else: a projection, a scalar, a list of scalars, ... --
    /// rendered by its own shape.
    NewShape,
}

thread_local! {
    /// Set by [`apply`] for the result about to be printed, and taken (and
    /// cleared) by [`take_reshaped`]. Thread-local because the generated
    /// commands call `apply` and then `print_result` back to back, with no
    /// `.await` in between, so both always run on the same thread.
    static RESHAPED: Cell<Option<Reshaped>> = const { Cell::new(None) };
}

/// Reshapes a result for output with a `--jmespath` expression, and records
/// for the next `output::print_result` on this thread whether the result is
/// still made of whole input objects.
pub fn apply(value: serde_json::Value, expression: &str) -> Result<serde_json::Value> {
    let result = evaluate(value.clone(), expression)?;
    let kind = if whole_objects_of(&result, &value) {
        Reshaped::WholeObjects
    } else {
        Reshaped::NewShape
    };
    RESHAPED.with(|reshaped| reshaped.set(Some(kind)));
    Ok(result)
}

/// Whether `result` is an object, or a list of objects, each equal to an
/// element of `input` (or to `input` itself, for a single object). JMESPath
/// hands objects back with their keys sorted, so they're compared by a
/// key-order-independent serialization.
fn whole_objects_of(result: &serde_json::Value, input: &serde_json::Value) -> bool {
    use serde_json::Value;
    let objects: Vec<&Value> = match result {
        Value::Array(items) => items.iter().collect(),
        Value::Object(_) => vec![result],
        _ => return false,
    };
    if !objects.iter().all(|o| o.is_object()) {
        return false;
    }
    let originals: HashSet<String> = match input {
        Value::Array(items) => items.iter().map(canonical).collect(),
        other => HashSet::from([canonical(other)]),
    };
    objects.iter().all(|o| originals.contains(&canonical(o)))
}

/// `value` serialized with every object's keys sorted.
fn canonical(value: &serde_json::Value) -> String {
    fn sorted(value: &serde_json::Value) -> serde_json::Value {
        match value {
            serde_json::Value::Object(map) => {
                let mut entries: Vec<_> = map.iter().collect();
                entries.sort_by(|a, b| a.0.cmp(b.0));
                serde_json::Value::Object(
                    entries
                        .into_iter()
                        .map(|(k, v)| (k.clone(), sorted(v)))
                        .collect(),
                )
            }
            serde_json::Value::Array(items) => {
                serde_json::Value::Array(items.iter().map(sorted).collect())
            }
            other => other.clone(),
        }
    }
    sorted(value).to_string()
}

/// Evaluates a `--jmespath` expression without marking anything for output,
/// e.g. a `wait` condition, after which the unreshaped object is printed.
pub fn evaluate(value: serde_json::Value, expression: &str) -> Result<serde_json::Value> {
    let compiled = jmespath::compile(expression)
        .map_err(|e| anyhow::anyhow!("invalid --jmespath expression: {e}"))?;
    let result = compiled
        .search(&value)
        .map_err(|e| anyhow::anyhow!("--jmespath evaluation failed: {e}"))?;
    serde_json::to_value(&result).context("failed to convert --jmespath result to JSON")
}

/// What [`apply`] made of the last result on this thread, if it reshaped
/// one since the last call; clears the mark.
pub fn take_reshaped() -> Option<Reshaped> {
    RESHAPED.with(|reshaped| reshaped.take())
}
