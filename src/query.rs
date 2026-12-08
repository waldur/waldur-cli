//! Hand-written: `--jmespath` client-side output projection via JMESPath
//! (like AWS CLI's `--query`), applied to a command's already-fetched result
//! before rendering. Distinct from server-side `--filter`: `--filter`
//! reduces what's fetched (fewer requests, less data over the wire);
//! `--jmespath` reshapes/narrows what's already been fetched (e.g. `[].name`,
//! or `[?blocked==\`true\`]`), for scripting or trimming agent context.

use anyhow::{Context, Result};
use std::cell::Cell;

thread_local! {
    /// Set when [`apply`] has reshaped a result that is about to be printed,
    /// so `output::print_result` renders table/tsv by the result's own shape
    /// instead of the resource's columns. Taken (and cleared) by
    /// [`take_reshaped`]. Thread-local because the generated commands call
    /// `apply` and then `print_result` back to back, with no `.await` in
    /// between, so both always run on the same thread.
    static RESHAPED: Cell<bool> = const { Cell::new(false) };
}

/// Reshapes a result for output with a `--jmespath` expression, and marks it
/// as reshaped for the next `output::print_result` on this thread.
pub fn apply(value: serde_json::Value, expression: &str) -> Result<serde_json::Value> {
    let result = evaluate(value, expression)?;
    RESHAPED.with(|reshaped| reshaped.set(true));
    Ok(result)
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

/// Whether [`apply`] reshaped a result on this thread since the last call;
/// clears the mark.
pub fn take_reshaped() -> bool {
    RESHAPED.with(|reshaped| reshaped.replace(false))
}
