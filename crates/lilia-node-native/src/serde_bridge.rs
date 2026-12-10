//! Direct serde bridge between Rust values and JavaScript values.
//!
//! Values cross the Node-API boundary through napi's serde support without an
//! intermediate encoding: byte buffers stay `Uint8Array`/`Buffer`, integers
//! wider than `u32` become `bigint`, and Rust enums keep their serde layout.

use std::sync::Arc;

use lilia_core::{BatchOperation, MutationResult};
use lilia_storage_sqlite::Database;
use napi::bindgen_prelude::Result;
use napi::{Env, ScopedTask, Unknown};

use crate::helpers::napi_error;

/// Applies a batch on the libuv thread pool, then converts the results to
/// JavaScript values on the main thread.
#[derive(Debug)]
pub struct BatchTask {
    database: Arc<Database>,
    operations: Vec<BatchOperation>,
}

impl BatchTask {
    pub fn new(database: &Arc<Database>, operations: Vec<BatchOperation>) -> Self {
        Self {
            database: Arc::clone(database),
            operations,
        }
    }
}

impl<'task> ScopedTask<'task> for BatchTask {
    type Output = Vec<MutationResult>;
    type JsValue = Unknown<'task>;

    fn compute(&mut self) -> Result<Self::Output> {
        self.database.batch(&self.operations).map_err(napi_error)
    }

    fn resolve(&mut self, env: &'task Env, output: Self::Output) -> Result<Self::JsValue> {
        env.to_js_value(&output)
    }
}
