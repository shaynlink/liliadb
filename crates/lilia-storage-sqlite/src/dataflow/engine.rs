use parking_lot::RwLock;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;

use lilia_core::{BatchOperation, Diff, Result};
use lilia_sqlite_native::{ChangeOp, ChangesetIterator, NativeConnection, RowChange};

use super::operators::DataflowSource;
use super::pipeline::DataflowPipeline;
use super::record::DataflowDoc;
use super::view::DataflowView;

/// Central engine managing reactive differential dataflow pipelines and views.
#[derive(Debug, Default)]
pub struct DataflowEngine {
    pub(crate) views: RwLock<HashMap<String, Arc<DataflowView>>>,
    pub(crate) pipelines: RwLock<Vec<Arc<DataflowPipeline>>>,
}

impl DataflowEngine {
    #[must_use]
    pub fn new() -> Self {
        Self {
            views: RwLock::new(HashMap::new()),
            pipelines: RwLock::new(Vec::new()),
        }
    }

    /// Checks if there are active registered dataflow pipelines.
    #[must_use]
    pub fn has_active_pipelines(&self) -> bool {
        let guard = self.pipelines.read();
        !guard.is_empty()
    }

    /// Returns an existing dataflow view by name.
    #[must_use]
    pub fn get_view(&self, name: &str) -> Option<Arc<DataflowView>> {
        let guard = self.views.read();
        guard.get(name).cloned()
    }

    /// Lists all registered dataflow view names.
    #[must_use]
    pub fn list_views(&self) -> Vec<String> {
        let guard = self.views.read();
        guard.keys().cloned().collect()
    }

    /// Unregisters and drops a dataflow view and its associated pipeline.
    pub fn drop_view(&self, name: &str, conn: Option<&NativeConnection>) -> bool {
        let mut views = self.views.write();
        let mut pipelines = self.pipelines.write();

        let removed_view = views.remove(name).is_some();
        pipelines.retain(|p| p.view.name() != name);

        if let Some(c) = conn {
            let _ = c.exec(&format!(
                "DELETE FROM _lilia_dataflow_views WHERE name = '{name}';"
            ));
        }

        removed_view
    }

    /// Ensures the catalog table for dataflow views exists.
    ///
    /// # Errors
    /// Propagates SQL errors.
    pub fn ensure_catalog(conn: &NativeConnection) -> Result<()> {
        conn.exec(
            "CREATE TABLE IF NOT EXISTS _lilia_dataflow_views (
                name TEXT PRIMARY KEY,
                source_name TEXT NOT NULL,
                definition TEXT NOT NULL,
                state_json TEXT NOT NULL,
                updated_at_ms INTEGER NOT NULL
            );",
        )
    }

    /// Loads persisted dataflow views from database on startup for warm start.
    pub fn load_persisted_views(&self, conn: &NativeConnection) {
        let _ = Self::ensure_catalog(conn);
        if let Ok(mut stmt) = conn
            .prepare("SELECT name, source_name, definition, state_json FROM _lilia_dataflow_views;")
        {
            while let Ok(true) = stmt.step() {
                let name = stmt.column_text(0).to_string();
                let source_name = stmt.column_text(1).to_string();
                let definition = stmt.column_text(2).to_string();
                let state_json = stmt.column_text(3);

                let view = Arc::new(DataflowView::new(&name, &source_name, &definition));
                view.load_state_from_json(state_json);

                let mut views = self.views.write();
                views.insert(name, view);
            }
        }
    }

    /// Registers a compiled pipeline, performs initial snapshot bootstrap, and links cascading listeners.
    ///
    /// # Errors
    /// Propagates SQL or bootstrap errors.
    pub fn register_pipeline(
        &self,
        pipeline: Arc<DataflowPipeline>,
        conn: &NativeConnection,
    ) -> Result<()> {
        Self::ensure_catalog(conn)?;

        let view_name = pipeline.view.name().to_string();

        // 1. Initial snapshot bootstrap
        match &pipeline.source {
            DataflowSource::Collection(collection) => {
                Self::bootstrap_collection(&pipeline, collection, conn);
            }
            DataflowSource::View(parent_view_name) => {
                if let Some(parent_view) = self.get_view(parent_view_name) {
                    // Bootstrap from parent view's existing state
                    for (k, v) in parent_view.all() {
                        let doc = DataflowDoc::new(&k, json!({ "key": k.clone(), "value": v }));
                        pipeline.process_diff(Diff::insert(doc), Some(conn));
                    }

                    // Register downstream cascade callback
                    let child_pipeline = Arc::clone(&pipeline);
                    parent_view.register_downstream(move |view_diff| {
                        let doc = DataflowDoc::new(
                            &view_diff.key,
                            json!({ "key": view_diff.key.clone(), "value": view_diff.new_value.unwrap_or(0.0) }),
                        );
                        let diff = Diff::new(doc, view_diff.weight);
                        child_pipeline.process_diff(diff, None);
                    });
                }
            }
        }

        // Persist initial view state
        let _ = pipeline.view.persist_state(conn);

        // Store view and pipeline in engine registry
        {
            let mut views = self.views.write();
            views.insert(view_name, Arc::clone(&pipeline.view));
        }
        {
            let mut pipelines = self.pipelines.write();
            pipelines.push(pipeline);
        }

        Ok(())
    }

    fn bootstrap_collection(
        pipeline: &Arc<DataflowPipeline>,
        collection: &str,
        conn: &NativeConnection,
    ) {
        let query = "SELECT id, value, format, dict_id FROM _lilia_json WHERE space = ?1;";
        let Ok(mut stmt) = conn.prepare(query) else {
            return;
        };
        let _ = stmt.bind_text_static(1, collection);

        while let Ok(true) = stmt.step() {
            let id = stmt.column_text(0).to_string();
            let val = if stmt.column_type(1) == lilia_sqlite_native::ffi::SQLITE_BLOB {
                let blob = stmt.column_blob(1);
                if blob.starts_with(b"LBJ\x01") {
                    if let Ok(doc) = lilia_core::json::BinaryDoc::from_bytes(blob.to_vec()) {
                        doc.to_json_value()
                    } else {
                        serde_json::Value::Null
                    }
                } else if let Ok(s) = std::str::from_utf8(blob) {
                    serde_json::from_str(s).unwrap_or(serde_json::Value::Null)
                } else {
                    serde_json::Value::Null
                }
            } else {
                let text = stmt.column_text(1);
                serde_json::from_str(text).unwrap_or(serde_json::Value::Null)
            };

            let doc = DataflowDoc::new(id, val);
            pipeline.process_diff(Diff::insert(doc), Some(conn));
        }
    }

    /// Dispatches committed batch operations directly to active dataflow pipelines.
    pub fn process_operations(&self, operations: &[BatchOperation], conn: &NativeConnection) {
        if operations.is_empty() || !self.has_active_pipelines() {
            return;
        }

        let pipelines: Vec<Arc<DataflowPipeline>> = self.pipelines.read().clone();
        for op in operations {
            match op {
                BatchOperation::JsonPut {
                    space, id, value, ..
                }
                | BatchOperation::JsonPutHlc {
                    space, id, value, ..
                } => {
                    let doc = DataflowDoc::new(id.clone(), value.clone());
                    dispatch_to_collection(&pipelines, space, conn, &[Diff::insert(doc)]);
                }
                BatchOperation::JsonDelete { space, id, .. } => {
                    let doc = DataflowDoc::new(id.clone(), serde_json::Value::Null);
                    dispatch_to_collection(&pipelines, space, conn, &[Diff::delete(doc)]);
                }
                BatchOperation::GraphAddEdge {
                    source,
                    target,
                    kind,
                    ..
                } => {
                    for jg in pipelines.iter().filter_map(|p| p.join_graph.as_ref()) {
                        jg.on_graph_edge_set(source, target, kind, conn);
                    }
                }
                BatchOperation::GraphRemoveEdge { source, kind, .. } => {
                    for jg in pipelines.iter().filter_map(|p| p.join_graph.as_ref()) {
                        jg.on_graph_edge_remove(source, kind);
                    }
                }
                _ => {}
            }
        }
    }

    /// Dispatches SQLite session changesets to active dataflow pipelines.
    pub fn process_changeset(&self, changeset: &[u8], conn: &NativeConnection) {
        if changeset.is_empty() || !self.has_active_pipelines() {
            return;
        }
        let Ok(mut iter) = ChangesetIterator::new(changeset) else {
            return;
        };

        let pipelines: Vec<Arc<DataflowPipeline>> = self.pipelines.read().clone();
        while let Ok(Some(change)) = iter.next_change() {
            match change.table.as_str() {
                "_lilia_json" => dispatch_json_change(&pipelines, &change, conn),
                "_lilia_graph_edges" => dispatch_edge_change(&pipelines, &change, conn),
                _ => {}
            }
        }
    }
}

/// Feeds `diffs`, in order, to every pipeline reading collection `space`, then
/// persists their views.
fn dispatch_to_collection(
    pipelines: &[Arc<DataflowPipeline>],
    space: &str,
    conn: &NativeConnection,
    diffs: &[Diff<DataflowDoc>],
) {
    for p in pipelines {
        if matches!(&p.source, DataflowSource::Collection(col) if col == space) {
            for diff in diffs {
                p.process_diff(diff.clone(), Some(conn));
            }
            p.view.persist_state(conn).ok();
        }
    }
}

/// Text value of column `index` in a changeset row image.
fn change_str(values: &[Option<serde_json::Value>], index: usize) -> Option<&str> {
    values.get(index)?.as_ref()?.as_str()
}

/// JSON value of column `index` in a changeset row image, `null` when absent.
fn change_value(values: &[Option<serde_json::Value>], index: usize) -> serde_json::Value {
    values
        .get(index)
        .and_then(Option::as_ref)
        .cloned()
        .unwrap_or(serde_json::Value::Null)
}

/// Text value of column `index`, from the new row image or else the old one.
fn change_str_either(change: &RowChange, index: usize) -> Option<&str> {
    change_str(&change.new_values, index).or_else(|| change_str(&change.old_values, index))
}

/// Applies one `_lilia_json` row change (`space`, `id`, `value`) to the pipelines.
fn dispatch_json_change(
    pipelines: &[Arc<DataflowPipeline>],
    change: &RowChange,
    conn: &NativeConnection,
) {
    match change.op {
        ChangeOp::Insert => {
            let row = &change.new_values;
            if let (Some(space), Some(id), Some(Some(value))) =
                (change_str(row, 0), change_str(row, 1), row.get(2))
            {
                let doc = DataflowDoc::new(id, value.clone());
                dispatch_to_collection(pipelines, space, conn, &[Diff::insert(doc)]);
            }
        }
        ChangeOp::Delete => {
            let row = &change.old_values;
            if let (Some(space), Some(id)) = (change_str(row, 0), change_str(row, 1)) {
                let doc = DataflowDoc::new(id, change_value(row, 2));
                dispatch_to_collection(pipelines, space, conn, &[Diff::delete(doc)]);
            }
        }
        ChangeOp::Update => {
            if let (Some(space), Some(id)) =
                (change_str_either(change, 0), change_str_either(change, 1))
            {
                let old_doc = DataflowDoc::new(id, change_value(&change.old_values, 2));
                let new_doc = DataflowDoc::new(id, change_value(&change.new_values, 2));
                let diffs = [Diff::delete(old_doc), Diff::insert(new_doc)];
                dispatch_to_collection(pipelines, space, conn, &diffs);
            }
        }
    }
}

/// Applies one `_lilia_graph_edges` row change (`source`, `target`, `kind`) to the join graphs.
fn dispatch_edge_change(
    pipelines: &[Arc<DataflowPipeline>],
    change: &RowChange,
    conn: &NativeConnection,
) {
    let (Some(source), Some(target), Some(kind)) = (
        change_str_either(change, 1),
        change_str_either(change, 2),
        change_str_either(change, 3),
    ) else {
        return;
    };
    for jg in pipelines.iter().filter_map(|p| p.join_graph.as_ref()) {
        match change.op {
            ChangeOp::Insert | ChangeOp::Update => jg.on_graph_edge_set(source, target, kind, conn),
            ChangeOp::Delete => jg.on_graph_edge_remove(source, kind),
        }
    }
}
