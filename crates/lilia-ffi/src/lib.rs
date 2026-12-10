#![allow(unsafe_code)]

uniffi::setup_scaffolding!();

pub mod c_abi;
pub use c_abi::*;

use std::sync::Arc;

use lilia_core::{Aes256GcmCodec, BatchOperation, Direction, ErrorCode, LiliaError};
use lilia_storage_sqlite::{Database, DatabaseOptions, ResourceProfile};

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum LiliaFfiError {
    #[error("Storage error: {0}")]
    Storage(String),
    #[error("Invalid input: {0}")]
    InvalidInput(String),
    #[error("Not found: {0}")]
    NotFound(String),
    #[error("Conflict: {0}")]
    Conflict(String),
    #[error("Constraint violation: {0}")]
    ConstraintViolation(String),
    #[error("Crypto error: {0}")]
    Crypto(String),
    #[error("Generic error: {0}")]
    Generic(String),
}

impl From<LiliaError> for LiliaFfiError {
    fn from(err: LiliaError) -> Self {
        match err.code {
            ErrorCode::Storage => LiliaFfiError::Storage(err.message),
            ErrorCode::InvalidInput => LiliaFfiError::InvalidInput(err.message),
            ErrorCode::NotFound => LiliaFfiError::NotFound(err.message),
            ErrorCode::Conflict => LiliaFfiError::Conflict(err.message),
            ErrorCode::ConstraintViolation => LiliaFfiError::ConstraintViolation(err.message),
            _ => LiliaFfiError::Generic(err.message),
        }
    }
}

impl From<serde_json::Error> for LiliaFfiError {
    fn from(err: serde_json::Error) -> Self {
        LiliaFfiError::InvalidInput(err.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiResourceProfile {
    Server,
    Mobile,
    Constrained,
}

impl From<FfiResourceProfile> for ResourceProfile {
    fn from(p: FfiResourceProfile) -> Self {
        match p {
            FfiResourceProfile::Server => ResourceProfile::Server,
            FfiResourceProfile::Mobile => ResourceProfile::Mobile,
            FfiResourceProfile::Constrained => ResourceProfile::Constrained,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiDirection {
    Outgoing,
    Incoming,
    Both,
}

impl From<FfiDirection> for Direction {
    fn from(d: FfiDirection) -> Self {
        match d {
            FfiDirection::Outgoing => Direction::Outbound,
            FfiDirection::Incoming => Direction::Inbound,
            FfiDirection::Both => Direction::Both,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, uniffi::Record)]
pub struct FfiKvEntry {
    pub namespace: String,
    pub key: Vec<u8>,
    pub value: Vec<u8>,
    pub version: u64,
    pub expires_at_ms: Option<i64>,
}

#[derive(Debug, Clone, serde::Serialize, uniffi::Record)]
pub struct FfiJsonEntry {
    pub space: String,
    pub id: String,
    pub value_json: String,
    pub version: u64,
}

#[derive(Debug, Clone, serde::Serialize, uniffi::Record)]
pub struct FfiGraphNode {
    pub graph: String,
    pub id: String,
    pub kind: String,
    pub metadata_json: String,
}

#[derive(Debug, Clone, serde::Serialize, uniffi::Record)]
pub struct FfiGraphEdge {
    pub graph: String,
    pub source: String,
    pub target: String,
    pub kind: String,
}

#[derive(Debug, Clone, serde::Serialize, uniffi::Record)]
pub struct FfiFtsHit {
    pub collection: String,
    pub doc_id: String,
    pub snippet: String,
    pub rank: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, uniffi::Record)]
pub struct FfiFtsSuggestion {
    pub term: String,
    pub distance: u8,
    pub doc_count: u32,
    pub exact_prefix: bool,
}

#[derive(Debug, Clone, serde::Serialize, uniffi::Record)]
pub struct FfiFtsFuzzyHit {
    pub collection: String,
    pub doc_id: String,
    pub snippet: String,
    pub rank: f64,
    pub edit_distance: u8,
    pub matched_terms: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, uniffi::Record)]
pub struct FfiFtsPhoneticHit {
    pub collection: String,
    pub doc_id: String,
    pub snippet: String,
    pub rank: f64,
    pub matched_terms: Vec<String>,
    pub phonetic_codes: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, uniffi::Record)]
pub struct FfiSqlQueryResult {
    pub columns: Vec<String>,
    pub rows_json: Vec<String>,
    pub rows_affected: u64,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, uniffi::Record)]
pub struct FfiTimeSeriesPoint {
    pub timestamp: i64,
    pub value: f64,
}

impl From<lilia_core::TimeSeriesPoint> for FfiTimeSeriesPoint {
    fn from(p: lilia_core::TimeSeriesPoint) -> Self {
        Self {
            timestamp: p.timestamp,
            value: p.value,
        }
    }
}

impl From<FfiTimeSeriesPoint> for lilia_core::TimeSeriesPoint {
    fn from(p: FfiTimeSeriesPoint) -> Self {
        Self {
            timestamp: p.timestamp,
            value: p.value,
        }
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, uniffi::Record)]
pub struct FfiTimeSeriesStats {
    pub min: f64,
    pub max: f64,
    pub avg: f64,
    pub sum: f64,
    pub count: u64,
}

impl From<lilia_core::TimeSeriesStats> for FfiTimeSeriesStats {
    fn from(s: lilia_core::TimeSeriesStats) -> Self {
        Self {
            min: s.min,
            max: s.max,
            avg: s.avg,
            sum: s.sum,
            count: s.count,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, uniffi::Enum)]
pub enum FfiDownsampleAggregation {
    Avg,
    Min,
    Max,
    Sum,
    First,
    Last,
    Count,
}

impl From<lilia_core::DownsampleAggregation> for FfiDownsampleAggregation {
    fn from(a: lilia_core::DownsampleAggregation) -> Self {
        match a {
            lilia_core::DownsampleAggregation::Avg => Self::Avg,
            lilia_core::DownsampleAggregation::Min => Self::Min,
            lilia_core::DownsampleAggregation::Max => Self::Max,
            lilia_core::DownsampleAggregation::Sum => Self::Sum,
            lilia_core::DownsampleAggregation::First => Self::First,
            lilia_core::DownsampleAggregation::Last => Self::Last,
            lilia_core::DownsampleAggregation::Count => Self::Count,
        }
    }
}

impl From<FfiDownsampleAggregation> for lilia_core::DownsampleAggregation {
    fn from(a: FfiDownsampleAggregation) -> Self {
        match a {
            FfiDownsampleAggregation::Avg => Self::Avg,
            FfiDownsampleAggregation::Min => Self::Min,
            FfiDownsampleAggregation::Max => Self::Max,
            FfiDownsampleAggregation::Sum => Self::Sum,
            FfiDownsampleAggregation::First => Self::First,
            FfiDownsampleAggregation::Last => Self::Last,
            FfiDownsampleAggregation::Count => Self::Count,
        }
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, uniffi::Record)]
pub struct FfiTimeSeriesRetentionRule {
    pub resolution_ms: i64,
    pub retention_ms: Option<i64>,
    pub aggregation: FfiDownsampleAggregation,
}

impl From<lilia_core::TimeSeriesRetentionRule> for FfiTimeSeriesRetentionRule {
    fn from(r: lilia_core::TimeSeriesRetentionRule) -> Self {
        Self {
            resolution_ms: r.resolution_ms,
            retention_ms: r.retention_ms,
            aggregation: r.aggregation.into(),
        }
    }
}

impl From<FfiTimeSeriesRetentionRule> for lilia_core::TimeSeriesRetentionRule {
    fn from(r: FfiTimeSeriesRetentionRule) -> Self {
        Self {
            resolution_ms: r.resolution_ms,
            retention_ms: r.retention_ms,
            aggregation: r.aggregation.into(),
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, uniffi::Record)]
pub struct FfiTimeSeriesLifecyclePolicy {
    pub series_pattern: String,
    pub rules: Vec<FfiTimeSeriesRetentionRule>,
}

impl From<lilia_core::TimeSeriesLifecyclePolicy> for FfiTimeSeriesLifecyclePolicy {
    fn from(p: lilia_core::TimeSeriesLifecyclePolicy) -> Self {
        Self {
            series_pattern: p.series_pattern,
            rules: p.rules.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<FfiTimeSeriesLifecyclePolicy> for lilia_core::TimeSeriesLifecyclePolicy {
    fn from(p: FfiTimeSeriesLifecyclePolicy) -> Self {
        Self {
            series_pattern: p.series_pattern,
            rules: p.rules.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, uniffi::Record)]
pub struct FfiTimeSeriesRetentionStats {
    pub series_processed: u64,
    pub downsampled_points_created: u64,
    pub chunks_pruned: u64,
    pub bytes_reclaimed_approx: u64,
}

impl From<lilia_core::TimeSeriesRetentionStats> for FfiTimeSeriesRetentionStats {
    fn from(s: lilia_core::TimeSeriesRetentionStats) -> Self {
        Self {
            series_processed: s.series_processed,
            downsampled_points_created: s.downsampled_points_created,
            chunks_pruned: s.chunks_pruned,
            bytes_reclaimed_approx: s.bytes_reclaimed_approx,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, uniffi::Record)]
pub struct FfiGpsPoint {
    pub timestamp: i64,
    pub latitude: f64,
    pub longitude: f64,
    pub altitude: Option<f64>,
    pub speed: Option<f64>,
    pub accuracy: Option<f64>,
}

impl From<lilia_core::GpsPoint> for FfiGpsPoint {
    fn from(p: lilia_core::GpsPoint) -> Self {
        Self {
            timestamp: p.timestamp,
            latitude: p.latitude,
            longitude: p.longitude,
            altitude: p.altitude,
            speed: p.speed,
            accuracy: p.accuracy,
        }
    }
}

impl From<FfiGpsPoint> for lilia_core::GpsPoint {
    fn from(p: FfiGpsPoint) -> Self {
        Self {
            timestamp: p.timestamp,
            latitude: p.latitude,
            longitude: p.longitude,
            altitude: p.altitude,
            speed: p.speed,
            accuracy: p.accuracy,
            h3_index: None,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, uniffi::Record)]
pub struct FfiGeofenceMatch {
    pub id: String,
    pub name: String,
    pub category: String,
    pub metadata: Option<String>,
}

impl From<lilia_core::GeofenceMatch> for FfiGeofenceMatch {
    fn from(m: lilia_core::GeofenceMatch) -> Self {
        Self {
            id: m.id,
            name: m.name,
            category: m.category,
            metadata: m.metadata,
        }
    }
}

/// Binding of [`lilia_core::compress_timeseries`].
///
/// # Errors
/// Returns the error of [`lilia_core::compress_timeseries`], mapped to [`LiliaFfiError`].
#[uniffi::export]
pub fn ts_compress_points(points: Vec<FfiTimeSeriesPoint>) -> Result<Vec<u8>, LiliaFfiError> {
    let core_points: Vec<lilia_core::TimeSeriesPoint> =
        points.into_iter().map(Into::into).collect();
    let comp = lilia_core::compress_timeseries(&core_points)?;
    Ok(comp)
}

/// Binding of [`lilia_core::decompress_timeseries`].
///
/// # Errors
/// Returns the error of [`lilia_core::decompress_timeseries`], mapped to
/// [`LiliaFfiError`].
#[uniffi::export]
pub fn ts_decompress_points(bytes: &[u8]) -> Result<Vec<FfiTimeSeriesPoint>, LiliaFfiError> {
    let core_points = lilia_core::decompress_timeseries(bytes)?;
    Ok(core_points.into_iter().map(Into::into).collect())
}

#[uniffi::export]
#[must_use]
pub fn geo_haversine_distance(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    lilia_core::haversine_distance_meters(lat1, lon1, lat2, lon2)
}

#[uniffi::export]
#[must_use]
pub fn geo_create_circle_polygon(
    center_lon: f64,
    center_lat: f64,
    radius_meters: f64,
    n_vertices: u32,
) -> String {
    lilia_core::circle_to_geopoly_json(center_lon, center_lat, radius_meters, n_vertices as usize)
}

#[derive(Debug, uniffi::Object)]
pub struct LiliaDatabase {
    inner: Arc<Database>,
}

#[uniffi::export]
impl LiliaDatabase {
    /// Open a database with a specific resource profile and optional encryption key.
    ///
    /// When `encryption_key` (32 bytes / 256 bits) is provided, transparent authenticated
    /// AES-256-GCM encryption is activated on the database file.
    ///
    /// # Errors
    /// Returns [`LiliaFfiError::Crypto`] if the encryption key is not 32 bytes, and the error
    /// of [`Database::open`], mapped to [`LiliaFfiError`].
    #[uniffi::constructor]
    pub fn open(
        path: &str,
        profile: FfiResourceProfile,
        encryption_key: Option<Vec<u8>>,
    ) -> Result<Arc<Self>, LiliaFfiError> {
        let mut opts = match profile {
            FfiResourceProfile::Server => DatabaseOptions::durable(path),
            FfiResourceProfile::Mobile => DatabaseOptions::mobile(path),
            FfiResourceProfile::Constrained => DatabaseOptions::constrained(path),
        };

        if let Some(key) = encryption_key {
            if key.len() != 32 {
                return Err(LiliaFfiError::Crypto(
                    "Encryption key must be exactly 32 bytes (256 bits)".into(),
                ));
            }
            let mut key_arr = [0u8; 32];
            key_arr.copy_from_slice(&key);
            opts = opts.with_codec(Arc::new(Aes256GcmCodec::from_key(key_arr)));
        }

        let db = Database::open(opts)?;
        Ok(Arc::new(Self {
            inner: Arc::new(db),
        }))
    }

    /// Open with a passphrase using PBKDF2-HMAC-SHA256 key derivation.
    ///
    /// # Errors
    /// Returns the error of [`Database::open`], mapped to [`LiliaFfiError`].
    #[uniffi::constructor]
    pub fn open_with_passphrase(
        path: &str,
        profile: FfiResourceProfile,
        passphrase: &str,
    ) -> Result<Arc<Self>, LiliaFfiError> {
        let mut opts = match profile {
            FfiResourceProfile::Server => DatabaseOptions::durable(path),
            FfiResourceProfile::Mobile => DatabaseOptions::mobile(path),
            FfiResourceProfile::Constrained => DatabaseOptions::constrained(path),
        };
        opts = opts.with_codec(Arc::new(Aes256GcmCodec::from_passphrase(passphrase)));
        let db = Database::open(opts)?;
        Ok(Arc::new(Self {
            inner: Arc::new(db),
        }))
    }

    /// Mobile lifecycle helper: flushes the WAL and commits any pending pages before
    /// the mobile OS suspends the app process.
    ///
    /// # Errors
    /// Returns the error of [`Database::checkpoint`], mapped to [`LiliaFfiError`].
    pub fn prepare_for_background(&self) -> Result<(), LiliaFfiError> {
        self.inner.checkpoint()?;
        Ok(())
    }

    // ==========================================
    // KEY / VALUE OPERATIONS (Sync & Async)
    // ==========================================

    /// Synchronous binding of [`Database::kv_get`].
    ///
    /// # Errors
    /// Returns the error of [`Database::kv_get`], mapped to [`LiliaFfiError`].
    pub fn kv_get_sync(
        &self,
        namespace: &str,
        key: &[u8],
    ) -> Result<Option<FfiKvEntry>, LiliaFfiError> {
        let entry = self.inner.kv_get(namespace, key)?;
        Ok(entry.map(|e| FfiKvEntry {
            namespace: e.namespace,
            key: e.key,
            value: e.value,
            version: e.version,
            expires_at_ms: e.expires_at_ms,
        }))
    }

    /// Asynchronous binding of [`Database::kv_get`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::kv_get`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn kv_get(
        &self,
        namespace: String,
        key: Vec<u8>,
    ) -> Result<Option<FfiKvEntry>, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let entry = db.kv_get(&namespace, &key)?;
            Ok(entry.map(|e| FfiKvEntry {
                namespace: e.namespace,
                key: e.key,
                value: e.value,
                version: e.version,
                expires_at_ms: e.expires_at_ms,
            }))
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous `kv_set`, applied through [`Database::batch`].
    ///
    /// # Errors
    /// Returns the error of [`Database::batch`], mapped to [`LiliaFfiError`].
    pub fn kv_set_sync(
        &self,
        namespace: String,
        key: Vec<u8>,
        value: Vec<u8>,
        expires_at_ms: Option<i64>,
    ) -> Result<u64, LiliaFfiError> {
        let results = self.inner.batch(&[BatchOperation::KvSet {
            namespace,
            key,
            value,
            if_version: None,
            expires_at_ms,
        }])?;
        Ok(results.first().and_then(|r| r.version).unwrap_or(0))
    }

    /// Asynchronous `kv_set`, applied through [`Database::batch`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::batch`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn kv_set(
        &self,
        namespace: String,
        key: Vec<u8>,
        value: Vec<u8>,
        expires_at_ms: Option<i64>,
    ) -> Result<u64, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let results = db.batch(&[BatchOperation::KvSet {
                namespace,
                key,
                value,
                if_version: None,
                expires_at_ms,
            }])?;
            Ok(results.first().and_then(|r| r.version).unwrap_or(0))
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous `kv_delete`, applied through [`Database::batch`].
    ///
    /// # Errors
    /// Returns the error of [`Database::batch`], mapped to [`LiliaFfiError`].
    pub fn kv_delete_sync(&self, namespace: String, key: Vec<u8>) -> Result<bool, LiliaFfiError> {
        let results = self.inner.batch(&[BatchOperation::KvDelete {
            namespace,
            key,
            if_version: None,
        }])?;
        Ok(results.first().is_some_and(|r| r.deleted))
    }

    /// Asynchronous `kv_delete`, applied through [`Database::batch`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::batch`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn kv_delete(&self, namespace: String, key: Vec<u8>) -> Result<bool, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let results = db.batch(&[BatchOperation::KvDelete {
                namespace,
                key,
                if_version: None,
            }])?;
            Ok(results.first().is_some_and(|r| r.deleted))
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::kv_scan`].
    ///
    /// # Errors
    /// Returns the error of [`Database::kv_scan`], mapped to [`LiliaFfiError`].
    #[expect(
        clippy::needless_pass_by_value,
        reason = "UniFFI lifts optional arguments only into owned values"
    )]
    pub fn kv_scan_sync(
        &self,
        namespace: &str,
        after: Option<Vec<u8>>,
        limit: u32,
    ) -> Result<Vec<FfiKvEntry>, LiliaFfiError> {
        let entries = self.inner.kv_scan(namespace, after.as_deref(), limit)?;
        Ok(entries
            .into_iter()
            .map(|e| FfiKvEntry {
                namespace: e.namespace,
                key: e.key,
                value: e.value,
                version: e.version,
                expires_at_ms: e.expires_at_ms,
            })
            .collect())
    }

    /// Asynchronous binding of [`Database::kv_scan`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::kv_scan`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn kv_scan(
        &self,
        namespace: String,
        after: Option<Vec<u8>>,
        limit: u32,
    ) -> Result<Vec<FfiKvEntry>, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let entries = db.kv_scan(&namespace, after.as_deref(), limit)?;
            Ok(entries
                .into_iter()
                .map(|e| FfiKvEntry {
                    namespace: e.namespace,
                    key: e.key,
                    value: e.value,
                    version: e.version,
                    expires_at_ms: e.expires_at_ms,
                })
                .collect())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    // ==========================================
    // JSON DOCUMENT OPERATIONS (Sync & Async)
    // ==========================================

    /// Synchronous binding of [`Database::json_get`].
    ///
    /// # Errors
    /// Returns the error of [`Database::json_get`], mapped to [`LiliaFfiError`].
    pub fn json_get_sync(
        &self,
        space: &str,
        id: &str,
    ) -> Result<Option<FfiJsonEntry>, LiliaFfiError> {
        let entry = self.inner.json_get(space, id)?;
        Ok(entry.map(|e| FfiJsonEntry {
            value_json: e.value().to_string(),
            space: e.space,
            id: e.id,
            version: e.version,
        }))
    }

    /// Asynchronous binding of [`Database::json_get`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::json_get`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn json_get(
        &self,
        space: String,
        id: String,
    ) -> Result<Option<FfiJsonEntry>, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let entry = db.json_get(&space, &id)?;
            Ok(entry.map(|e| FfiJsonEntry {
                value_json: e.value().to_string(),
                space: e.space,
                id: e.id,
                version: e.version,
            }))
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous `json_put`, applied through [`Database::batch`].
    ///
    /// # Errors
    /// Returns [`LiliaFfiError::InvalidInput`] if a JSON argument does not parse, and the
    /// error of [`Database::batch`], mapped to [`LiliaFfiError`].
    pub fn json_put_sync(
        &self,
        space: String,
        id: String,
        value_json: &str,
    ) -> Result<u64, LiliaFfiError> {
        let parsed: serde_json::Value = serde_json::from_str(value_json)?;
        let results = self.inner.batch(&[BatchOperation::JsonPut {
            space,
            id,
            value: parsed,
            if_version: None,
        }])?;
        Ok(results.first().and_then(|r| r.version).unwrap_or(0))
    }

    /// Asynchronous `json_put`, applied through [`Database::batch`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns [`LiliaFfiError::InvalidInput`] if a JSON argument does not parse, the error
    /// of [`Database::batch`], mapped to [`LiliaFfiError`], and [`LiliaFfiError::Generic`] if
    /// the blocking task panics.
    pub async fn json_put(
        &self,
        space: String,
        id: String,
        value_json: String,
    ) -> Result<u64, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let parsed: serde_json::Value = serde_json::from_str(&value_json)?;
            let results = db.batch(&[BatchOperation::JsonPut {
                space,
                id,
                value: parsed,
                if_version: None,
            }])?;
            Ok(results.first().and_then(|r| r.version).unwrap_or(0))
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous `json_delete`, applied through [`Database::batch`].
    ///
    /// # Errors
    /// Returns the error of [`Database::batch`], mapped to [`LiliaFfiError`].
    pub fn json_delete_sync(&self, space: String, id: String) -> Result<bool, LiliaFfiError> {
        let results = self.inner.batch(&[BatchOperation::JsonDelete {
            space,
            id,
            if_version: None,
        }])?;
        Ok(results.first().is_some_and(|r| r.deleted))
    }

    /// Asynchronous `json_delete`, applied through [`Database::batch`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::batch`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn json_delete(&self, space: String, id: String) -> Result<bool, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let results = db.batch(&[BatchOperation::JsonDelete {
                space,
                id,
                if_version: None,
            }])?;
            Ok(results.first().is_some_and(|r| r.deleted))
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::json_find`].
    ///
    /// # Errors
    /// Returns [`LiliaFfiError::InvalidInput`] if a JSON argument does not parse, and the
    /// error of [`Database::json_find`], mapped to [`LiliaFfiError`].
    #[expect(
        clippy::needless_pass_by_value,
        reason = "UniFFI lifts optional arguments only into owned values"
    )]
    pub fn json_find_sync(
        &self,
        space: &str,
        query_json: &str,
        after_id: Option<String>,
        limit: u32,
    ) -> Result<Vec<FfiJsonEntry>, LiliaFfiError> {
        let parsed: serde_json::Value = serde_json::from_str(query_json)?;
        let map = parsed.as_object().ok_or_else(|| {
            LiliaFfiError::InvalidInput("query_json must be a JSON object".into())
        })?;
        let entries = self
            .inner
            .json_find(space, map, after_id.as_deref(), limit)?;
        Ok(entries
            .into_iter()
            .map(|e| FfiJsonEntry {
                value_json: e.value().to_string(),
                space: e.space,
                id: e.id,
                version: e.version,
            })
            .collect())
    }

    /// Asynchronous binding of [`Database::json_find`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns [`LiliaFfiError::InvalidInput`] if a JSON argument does not parse, the error
    /// of [`Database::json_find`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn json_find(
        &self,
        space: String,
        query_json: String,
        after_id: Option<String>,
        limit: u32,
    ) -> Result<Vec<FfiJsonEntry>, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let parsed: serde_json::Value = serde_json::from_str(&query_json)?;
            let map = parsed.as_object().ok_or_else(|| {
                LiliaFfiError::InvalidInput("query_json must be a JSON object".into())
            })?;
            let entries = db.json_find(&space, map, after_id.as_deref(), limit)?;
            Ok(entries
                .into_iter()
                .map(|e| FfiJsonEntry {
                    value_json: e.value().to_string(),
                    space: e.space,
                    id: e.id,
                    version: e.version,
                })
                .collect())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    // ==========================================
    // GRAPH OPERATIONS (Sync & Async)
    // ==========================================

    /// Synchronous binding of [`Database::graph_set_node`].
    ///
    /// # Errors
    /// Returns [`LiliaFfiError::InvalidInput`] if a JSON argument does not parse, and the
    /// error of [`Database::graph_set_node`], mapped to [`LiliaFfiError`].
    pub fn graph_set_node_sync(
        &self,
        graph: &str,
        id: &str,
        kind: &str,
        metadata_json: &str,
    ) -> Result<(), LiliaFfiError> {
        let meta: serde_json::Value = serde_json::from_str(metadata_json)?;
        self.inner.graph_set_node(graph, id, kind, &meta)?;
        Ok(())
    }

    /// Asynchronous binding of [`Database::graph_set_node`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns [`LiliaFfiError::InvalidInput`] if a JSON argument does not parse, the error
    /// of [`Database::graph_set_node`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn graph_set_node(
        &self,
        graph: String,
        id: String,
        kind: String,
        metadata_json: String,
    ) -> Result<(), LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let meta: serde_json::Value = serde_json::from_str(&metadata_json)?;
            db.graph_set_node(&graph, &id, &kind, &meta)?;
            Ok(())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::graph_get_node`].
    ///
    /// # Errors
    /// Returns the error of [`Database::graph_get_node`], mapped to [`LiliaFfiError`].
    pub fn graph_get_node_sync(
        &self,
        graph: &str,
        id: &str,
    ) -> Result<Option<FfiGraphNode>, LiliaFfiError> {
        let node = self.inner.graph_get_node(graph, id)?;
        Ok(node.map(|n| FfiGraphNode {
            graph: n.graph,
            id: n.id,
            kind: n.kind,
            metadata_json: n.metadata.to_string(),
        }))
    }

    /// Asynchronous binding of [`Database::graph_get_node`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::graph_get_node`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn graph_get_node(
        &self,
        graph: String,
        id: String,
    ) -> Result<Option<FfiGraphNode>, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let node = db.graph_get_node(&graph, &id)?;
            Ok(node.map(|n| FfiGraphNode {
                graph: n.graph,
                id: n.id,
                kind: n.kind,
                metadata_json: n.metadata.to_string(),
            }))
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::graph_delete_node`].
    ///
    /// # Errors
    /// Returns the error of [`Database::graph_delete_node`], mapped to [`LiliaFfiError`].
    pub fn graph_delete_node_sync(&self, graph: &str, id: &str) -> Result<bool, LiliaFfiError> {
        let res = self.inner.graph_delete_node(graph, id)?;
        Ok(res)
    }

    /// Asynchronous binding of [`Database::graph_delete_node`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::graph_delete_node`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn graph_delete_node(
        &self,
        graph: String,
        id: String,
    ) -> Result<bool, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let res = db.graph_delete_node(&graph, &id)?;
            Ok(res)
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::graph_add_edge`].
    ///
    /// # Errors
    /// Returns the error of [`Database::graph_add_edge`], mapped to [`LiliaFfiError`].
    pub fn graph_add_edge_sync(
        &self,
        graph: &str,
        source: &str,
        target: &str,
        kind: &str,
    ) -> Result<(), LiliaFfiError> {
        self.inner.graph_add_edge(graph, source, target, kind)?;
        Ok(())
    }

    /// Asynchronous binding of [`Database::graph_add_edge`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::graph_add_edge`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn graph_add_edge(
        &self,
        graph: String,
        source: String,
        target: String,
        kind: String,
    ) -> Result<(), LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            db.graph_add_edge(&graph, &source, &target, &kind)?;
            Ok(())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::graph_remove_edge`].
    ///
    /// # Errors
    /// Returns the error of [`Database::graph_remove_edge`], mapped to [`LiliaFfiError`].
    pub fn graph_remove_edge_sync(
        &self,
        graph: &str,
        source: &str,
        target: &str,
        kind: &str,
    ) -> Result<bool, LiliaFfiError> {
        let res = self.inner.graph_remove_edge(graph, source, target, kind)?;
        Ok(res)
    }

    /// Asynchronous binding of [`Database::graph_remove_edge`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::graph_remove_edge`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn graph_remove_edge(
        &self,
        graph: String,
        source: String,
        target: String,
        kind: String,
    ) -> Result<bool, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let res = db.graph_remove_edge(&graph, &source, &target, &kind)?;
            Ok(res)
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::graph_neighbors`].
    ///
    /// # Errors
    /// Returns the error of [`Database::graph_neighbors`], mapped to [`LiliaFfiError`].
    #[expect(
        clippy::needless_pass_by_value,
        reason = "UniFFI lifts optional arguments only into owned values"
    )]
    pub fn graph_neighbors_sync(
        &self,
        graph: &str,
        node_id: &str,
        direction: FfiDirection,
        kind_filter: Option<String>,
    ) -> Result<Vec<String>, LiliaFfiError> {
        let neighbors =
            self.inner
                .graph_neighbors(graph, node_id, direction.into(), kind_filter.as_deref())?;
        Ok(neighbors)
    }

    /// Asynchronous binding of [`Database::graph_neighbors`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::graph_neighbors`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn graph_neighbors(
        &self,
        graph: String,
        node_id: String,
        direction: FfiDirection,
        kind_filter: Option<String>,
    ) -> Result<Vec<String>, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let neighbors =
                db.graph_neighbors(&graph, &node_id, direction.into(), kind_filter.as_deref())?;
            Ok(neighbors)
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::graph_reachability`].
    ///
    /// # Errors
    /// Returns the error of [`Database::graph_reachability`], mapped to [`LiliaFfiError`].
    pub fn graph_reachability_sync(
        &self,
        graph: &str,
        start_nodes: &[String],
        direction: FfiDirection,
    ) -> Result<Vec<String>, LiliaFfiError> {
        let res = self
            .inner
            .graph_reachability(graph, start_nodes, direction.into())?;
        Ok(res)
    }

    /// Asynchronous binding of [`Database::graph_reachability`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::graph_reachability`], mapped to [`LiliaFfiError`],
    /// and [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn graph_reachability(
        &self,
        graph: String,
        start_nodes: Vec<String>,
        direction: FfiDirection,
    ) -> Result<Vec<String>, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let res = db.graph_reachability(&graph, &start_nodes, direction.into())?;
            Ok(res)
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    // ==========================================
    // FULL-TEXT SEARCH (FTS5) (Sync & Async)
    // ==========================================

    /// Synchronous binding of [`Database::fts_index`].
    ///
    /// # Errors
    /// Returns the error of [`Database::fts_index`], mapped to [`LiliaFfiError`].
    pub fn fts_index_sync(
        &self,
        collection: &str,
        doc_id: &str,
        content: &str,
    ) -> Result<(), LiliaFfiError> {
        self.inner.fts_index(collection, doc_id, content)?;
        Ok(())
    }

    /// Asynchronous binding of [`Database::fts_index`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::fts_index`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn fts_index(
        &self,
        collection: String,
        doc_id: String,
        content: String,
    ) -> Result<(), LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            db.fts_index(&collection, &doc_id, &content)?;
            Ok(())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::fts_delete`].
    ///
    /// # Errors
    /// Returns the error of [`Database::fts_delete`], mapped to [`LiliaFfiError`].
    pub fn fts_delete_sync(&self, collection: &str, doc_id: &str) -> Result<bool, LiliaFfiError> {
        let res = self.inner.fts_delete(collection, doc_id)?;
        Ok(res)
    }

    /// Asynchronous binding of [`Database::fts_delete`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::fts_delete`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn fts_delete(
        &self,
        collection: String,
        doc_id: String,
    ) -> Result<bool, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let res = db.fts_delete(&collection, &doc_id)?;
            Ok(res)
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::fts_search`].
    ///
    /// # Errors
    /// Returns the error of [`Database::fts_search`], mapped to [`LiliaFfiError`].
    pub fn fts_search_sync(
        &self,
        collection: &str,
        query: &str,
        limit: u32,
    ) -> Result<Vec<FfiFtsHit>, LiliaFfiError> {
        let hits = self.inner.fts_search(collection, query, limit)?;
        Ok(hits
            .into_iter()
            .map(|h| FfiFtsHit {
                collection: h.collection,
                doc_id: h.doc_id,
                snippet: h.snippet,
                rank: h.rank,
            })
            .collect())
    }

    /// Asynchronous binding of [`Database::fts_search`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::fts_search`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn fts_search(
        &self,
        collection: String,
        query: String,
        limit: u32,
    ) -> Result<Vec<FfiFtsHit>, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let hits = db.fts_search(&collection, &query, limit)?;
            Ok(hits
                .into_iter()
                .map(|h| FfiFtsHit {
                    collection: h.collection,
                    doc_id: h.doc_id,
                    snippet: h.snippet,
                    rank: h.rank,
                })
                .collect())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::fts_suggest`].
    ///
    /// # Errors
    /// Returns the error of [`Database::fts_suggest`], mapped to [`LiliaFfiError`].
    pub fn fts_suggest_sync(
        &self,
        collection: &str,
        prefix: &str,
        max_distance: u8,
        limit: u32,
    ) -> Result<Vec<FfiFtsSuggestion>, LiliaFfiError> {
        let items = self
            .inner
            .fts_suggest(collection, prefix, max_distance, limit)?;
        Ok(items
            .into_iter()
            .map(|s| FfiFtsSuggestion {
                term: s.term,
                distance: s.distance,
                doc_count: s.doc_count,
                exact_prefix: s.exact_prefix,
            })
            .collect())
    }

    /// Asynchronous binding of [`Database::fts_suggest`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::fts_suggest`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn fts_suggest(
        &self,
        collection: String,
        prefix: String,
        max_distance: u8,
        limit: u32,
    ) -> Result<Vec<FfiFtsSuggestion>, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let items = db.fts_suggest(&collection, &prefix, max_distance, limit)?;
            Ok(items
                .into_iter()
                .map(|s| FfiFtsSuggestion {
                    term: s.term,
                    distance: s.distance,
                    doc_count: s.doc_count,
                    exact_prefix: s.exact_prefix,
                })
                .collect())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::fts_fuzzy_search`].
    ///
    /// # Errors
    /// Returns the error of [`Database::fts_fuzzy_search`], mapped to [`LiliaFfiError`].
    pub fn fts_fuzzy_search_sync(
        &self,
        collection: &str,
        query: &str,
        max_distance: u8,
        limit: u32,
    ) -> Result<Vec<FfiFtsFuzzyHit>, LiliaFfiError> {
        let hits = self
            .inner
            .fts_fuzzy_search(collection, query, max_distance, limit)?;
        Ok(hits
            .into_iter()
            .map(|h| FfiFtsFuzzyHit {
                collection: h.collection,
                doc_id: h.doc_id,
                snippet: h.snippet,
                rank: h.rank,
                edit_distance: h.edit_distance,
                matched_terms: h.matched_terms,
            })
            .collect())
    }

    /// Asynchronous binding of [`Database::fts_fuzzy_search`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::fts_fuzzy_search`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn fts_fuzzy_search(
        &self,
        collection: String,
        query: String,
        max_distance: u8,
        limit: u32,
    ) -> Result<Vec<FfiFtsFuzzyHit>, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let hits = db.fts_fuzzy_search(&collection, &query, max_distance, limit)?;
            Ok(hits
                .into_iter()
                .map(|h| FfiFtsFuzzyHit {
                    collection: h.collection,
                    doc_id: h.doc_id,
                    snippet: h.snippet,
                    rank: h.rank,
                    edit_distance: h.edit_distance,
                    matched_terms: h.matched_terms,
                })
                .collect())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::fts_phonetic_search`].
    ///
    /// # Errors
    /// Returns the error of [`Database::fts_phonetic_search`], mapped to [`LiliaFfiError`].
    pub fn fts_phonetic_search_sync(
        &self,
        collection: &str,
        query: &str,
        limit: u32,
    ) -> Result<Vec<FfiFtsPhoneticHit>, LiliaFfiError> {
        let hits = self.inner.fts_phonetic_search(collection, query, limit)?;
        Ok(hits
            .into_iter()
            .map(|h| FfiFtsPhoneticHit {
                collection: h.collection,
                doc_id: h.doc_id,
                snippet: h.snippet,
                rank: h.rank,
                matched_terms: h.matched_terms,
                phonetic_codes: h.phonetic_codes,
            })
            .collect())
    }

    /// Asynchronous binding of [`Database::fts_phonetic_search`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::fts_phonetic_search`], mapped to [`LiliaFfiError`],
    /// and [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn fts_phonetic_search(
        &self,
        collection: String,
        query: String,
        limit: u32,
    ) -> Result<Vec<FfiFtsPhoneticHit>, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let hits = db.fts_phonetic_search(&collection, &query, limit)?;
            Ok(hits
                .into_iter()
                .map(|h| FfiFtsPhoneticHit {
                    collection: h.collection,
                    doc_id: h.doc_id,
                    snippet: h.snippet,
                    rank: h.rank,
                    matched_terms: h.matched_terms,
                    phonetic_codes: h.phonetic_codes,
                })
                .collect())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::fts_load_dictionary`].
    ///
    /// # Errors
    /// Returns the error of [`Database::fts_load_dictionary`], mapped to [`LiliaFfiError`].
    pub fn fts_load_dictionary_sync(
        &self,
        collection: &str,
        words: &[String],
    ) -> Result<(), LiliaFfiError> {
        let word_refs: Vec<&str> = words.iter().map(String::as_str).collect();
        self.inner.fts_load_dictionary(collection, &word_refs)?;
        Ok(())
    }

    /// Asynchronous binding of [`Database::fts_load_dictionary`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::fts_load_dictionary`], mapped to [`LiliaFfiError`],
    /// and [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn fts_load_dictionary(
        &self,
        collection: String,
        words: Vec<String>,
    ) -> Result<(), LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let word_refs: Vec<&str> = words.iter().map(String::as_str).collect();
            db.fts_load_dictionary(&collection, &word_refs)?;
            Ok(())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    // ==========================================
    // SQL ANALYTICS (Sync & Async)
    // ==========================================

    /// Synchronous binding of [`Database::sql_query`].
    ///
    /// # Errors
    /// Returns [`LiliaFfiError::InvalidInput`] if a JSON argument does not parse, and the
    /// error of [`Database::sql_query`], mapped to [`LiliaFfiError`].
    pub fn sql_query_sync(
        &self,
        sql: &str,
        params_json: Option<String>,
    ) -> Result<FfiSqlQueryResult, LiliaFfiError> {
        let params: Vec<serde_json::Value> = match params_json {
            Some(json_str) => serde_json::from_str(&json_str)?,
            None => Vec::new(),
        };
        let res = self.inner.sql_query(sql, &params)?;
        let rows_json = res
            .rows
            .into_iter()
            .map(|row| serde_json::to_string(&row).unwrap_or_else(|_| "[]".into()))
            .collect();
        Ok(FfiSqlQueryResult {
            columns: res.columns,
            rows_json,
            rows_affected: res.rows_affected,
        })
    }

    /// Asynchronous binding of [`Database::sql_query`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns [`LiliaFfiError::InvalidInput`] if a JSON argument does not parse, the error
    /// of [`Database::sql_query`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn sql_query(
        &self,
        sql: String,
        params_json: Option<String>,
    ) -> Result<FfiSqlQueryResult, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let params: Vec<serde_json::Value> = match params_json {
                Some(json_str) => serde_json::from_str(&json_str)?,
                None => Vec::new(),
            };
            let res = db.sql_query(&sql, &params)?;
            let rows_json = res
                .rows
                .into_iter()
                .map(|row| serde_json::to_string(&row).unwrap_or_else(|_| "[]".into()))
                .collect();
            Ok(FfiSqlQueryResult {
                columns: res.columns,
                rows_json,
                rows_affected: res.rows_affected,
            })
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Register a sandboxed WebAssembly User-Defined Function (UDF).
    ///
    /// # Errors
    /// Returns the error of [`Database::register_wasm_udf_with_config`], mapped to
    /// [`LiliaFfiError`].
    pub fn register_wasm_udf(
        &self,
        name: &str,
        bytecode: &[u8],
        memory_limit_bytes: Option<u64>,
        fuel_limit: Option<u64>,
        persistent: Option<bool>,
    ) -> Result<(), LiliaFfiError> {
        let mut config = lilia_storage_sqlite::WasmUdfConfig::default();
        if let Some(mem) = memory_limit_bytes {
            if mem > 0 {
                config.memory_limit_bytes = usize::try_from(mem).unwrap_or(usize::MAX);
            }
        }
        if let Some(fuel) = fuel_limit {
            if fuel > 0 {
                config.fuel_limit = fuel;
            }
        }
        self.inner
            .register_wasm_udf_with_config(name, bytecode, config, persistent.unwrap_or(true))
            .map_err(Into::into)
    }

    /// Unregister a WebAssembly User-Defined Function (UDF).
    ///
    /// # Errors
    /// Returns the error of [`Database::unregister_wasm_udf`], mapped to [`LiliaFfiError`].
    pub fn unregister_wasm_udf(&self, name: &str) -> Result<bool, LiliaFfiError> {
        self.inner.unregister_wasm_udf(name).map_err(Into::into)
    }

    /// List all registered WebAssembly User-Defined Functions as a JSON string.
    ///
    /// # Errors
    /// Returns the error of [`Database::list_wasm_udfs`], mapped to [`LiliaFfiError`].
    pub fn list_wasm_udfs_json(&self) -> Result<String, LiliaFfiError> {
        let list = self.inner.list_wasm_udfs();
        serde_json::to_string(&list).map_err(|e| LiliaFfiError::Storage(e.to_string()))
    }

    // ==========================================
    // MAINTENANCE & CHECKS (Sync & Async)
    // ==========================================

    /// Synchronous binding of [`Database::checkpoint`].
    ///
    /// # Errors
    /// Returns the error of [`Database::checkpoint`], mapped to [`LiliaFfiError`].
    pub fn checkpoint_sync(&self) -> Result<(), LiliaFfiError> {
        self.inner.checkpoint()?;
        Ok(())
    }

    /// Asynchronous binding of [`Database::checkpoint`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::checkpoint`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn checkpoint(&self) -> Result<(), LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            db.checkpoint()?;
            Ok(())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::backup`].
    ///
    /// # Errors
    /// Returns the error of [`Database::backup`], mapped to [`LiliaFfiError`].
    pub fn backup_sync(&self, destination_path: String) -> Result<(), LiliaFfiError> {
        self.inner.backup(destination_path)?;
        Ok(())
    }

    /// Asynchronous binding of [`Database::backup`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::backup`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn backup(&self, destination_path: String) -> Result<(), LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            db.backup(destination_path)?;
            Ok(())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::quick_check`].
    ///
    /// # Errors
    /// Returns the error of [`Database::quick_check`], mapped to [`LiliaFfiError`].
    pub fn quick_check_sync(&self) -> Result<bool, LiliaFfiError> {
        let ok = self.inner.quick_check()?;
        Ok(ok)
    }

    /// Asynchronous binding of [`Database::quick_check`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::quick_check`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn quick_check(&self) -> Result<bool, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let ok = db.quick_check()?;
            Ok(ok)
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    // ==========================================
    // TIME-SERIES HEALTH SENSORS (Sync & Async)
    // ==========================================

    /// Synchronous binding of [`Database::ts_append_points`].
    ///
    /// # Errors
    /// Returns the error of [`Database::ts_append_points`], mapped to [`LiliaFfiError`].
    pub fn ts_append_points_sync(
        &self,
        series_id: &str,
        points: Vec<FfiTimeSeriesPoint>,
    ) -> Result<(), LiliaFfiError> {
        let core_points: Vec<lilia_core::TimeSeriesPoint> =
            points.into_iter().map(Into::into).collect();
        self.inner.ts_append_points(series_id, &core_points)?;
        Ok(())
    }

    /// Asynchronous binding of [`Database::ts_append_points`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::ts_append_points`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn ts_append_points(
        &self,
        series_id: String,
        points: Vec<FfiTimeSeriesPoint>,
    ) -> Result<(), LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let core_points: Vec<lilia_core::TimeSeriesPoint> =
                points.into_iter().map(Into::into).collect();
            db.ts_append_points(&series_id, &core_points)?;
            Ok(())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::ts_query_range`].
    ///
    /// # Errors
    /// Returns the error of [`Database::ts_query_range`], mapped to [`LiliaFfiError`].
    pub fn ts_query_range_sync(
        &self,
        series_id: &str,
        start_time: i64,
        end_time: i64,
    ) -> Result<Vec<FfiTimeSeriesPoint>, LiliaFfiError> {
        let pts = self.inner.ts_query_range(series_id, start_time, end_time)?;
        Ok(pts.into_iter().map(Into::into).collect())
    }

    /// Asynchronous binding of [`Database::ts_query_range`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::ts_query_range`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn ts_query_range(
        &self,
        series_id: String,
        start_time: i64,
        end_time: i64,
    ) -> Result<Vec<FfiTimeSeriesPoint>, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let pts = db.ts_query_range(&series_id, start_time, end_time)?;
            Ok(pts.into_iter().map(Into::into).collect())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::ts_query_stats`].
    ///
    /// # Errors
    /// Returns the error of [`Database::ts_query_stats`], mapped to [`LiliaFfiError`].
    pub fn ts_query_stats_sync(
        &self,
        series_id: &str,
        start_time: i64,
        end_time: i64,
    ) -> Result<Option<FfiTimeSeriesStats>, LiliaFfiError> {
        let stats = self.inner.ts_query_stats(series_id, start_time, end_time)?;
        Ok(stats.map(Into::into))
    }

    /// Asynchronous binding of [`Database::ts_query_stats`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::ts_query_stats`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn ts_query_stats(
        &self,
        series_id: String,
        start_time: i64,
        end_time: i64,
    ) -> Result<Option<FfiTimeSeriesStats>, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let stats = db.ts_query_stats(&series_id, start_time, end_time)?;
            Ok(stats.map(Into::into))
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::ts_query_auto`].
    ///
    /// # Errors
    /// Returns the error of [`Database::ts_query_auto`], mapped to [`LiliaFfiError`].
    pub fn ts_query_auto_sync(
        &self,
        series_id: &str,
        start_time: i64,
        end_time: i64,
        max_points: u32,
    ) -> Result<Vec<FfiTimeSeriesPoint>, LiliaFfiError> {
        let pts = self
            .inner
            .ts_query_auto(series_id, start_time, end_time, max_points as usize)?;
        Ok(pts.into_iter().map(Into::into).collect())
    }

    /// Asynchronous binding of [`Database::ts_query_auto`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::ts_query_auto`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn ts_query_auto(
        &self,
        series_id: String,
        start_time: i64,
        end_time: i64,
        max_points: u32,
    ) -> Result<Vec<FfiTimeSeriesPoint>, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let pts = db.ts_query_auto(&series_id, start_time, end_time, max_points as usize)?;
            Ok(pts.into_iter().map(Into::into).collect())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::ts_query_range_with_resolution`].
    ///
    /// # Errors
    /// Returns the error of [`Database::ts_query_range_with_resolution`], mapped to
    /// [`LiliaFfiError`].
    pub fn ts_query_range_with_resolution_sync(
        &self,
        series_id: &str,
        resolution_ms: i64,
        start_time: i64,
        end_time: i64,
    ) -> Result<Vec<FfiTimeSeriesPoint>, LiliaFfiError> {
        let pts = self.inner.ts_query_range_with_resolution(
            series_id,
            resolution_ms,
            start_time,
            end_time,
        )?;
        Ok(pts.into_iter().map(Into::into).collect())
    }

    /// Asynchronous binding of [`Database::ts_query_range_with_resolution`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::ts_query_range_with_resolution`], mapped to
    /// [`LiliaFfiError`], and [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn ts_query_range_with_resolution(
        &self,
        series_id: String,
        resolution_ms: i64,
        start_time: i64,
        end_time: i64,
    ) -> Result<Vec<FfiTimeSeriesPoint>, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let pts =
                db.ts_query_range_with_resolution(&series_id, resolution_ms, start_time, end_time)?;
            Ok(pts.into_iter().map(Into::into).collect())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::ts_set_policy`].
    ///
    /// # Errors
    /// Returns the error of [`Database::ts_set_policy`], mapped to [`LiliaFfiError`].
    pub fn ts_set_policy_sync(
        &self,
        policy: FfiTimeSeriesLifecyclePolicy,
    ) -> Result<(), LiliaFfiError> {
        let core_policy: lilia_core::TimeSeriesLifecyclePolicy = policy.into();
        self.inner.ts_set_policy(&core_policy)?;
        Ok(())
    }

    /// Asynchronous binding of [`Database::ts_set_policy`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::ts_set_policy`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn ts_set_policy(
        &self,
        policy: FfiTimeSeriesLifecyclePolicy,
    ) -> Result<(), LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let core_policy: lilia_core::TimeSeriesLifecyclePolicy = policy.into();
            db.ts_set_policy(&core_policy)?;
            Ok(())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::ts_get_policy`].
    ///
    /// # Errors
    /// Returns the error of [`Database::ts_get_policy`], mapped to [`LiliaFfiError`].
    pub fn ts_get_policy_sync(
        &self,
        series_pattern: &str,
    ) -> Result<Option<FfiTimeSeriesLifecyclePolicy>, LiliaFfiError> {
        let policy = self.inner.ts_get_policy(series_pattern)?;
        Ok(policy.map(Into::into))
    }

    /// Asynchronous binding of [`Database::ts_get_policy`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::ts_get_policy`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn ts_get_policy(
        &self,
        series_pattern: String,
    ) -> Result<Option<FfiTimeSeriesLifecyclePolicy>, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let policy = db.ts_get_policy(&series_pattern)?;
            Ok(policy.map(Into::into))
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::ts_list_policies`].
    ///
    /// # Errors
    /// Returns the error of [`Database::ts_list_policies`], mapped to [`LiliaFfiError`].
    pub fn ts_list_policies_sync(
        &self,
    ) -> Result<Vec<FfiTimeSeriesLifecyclePolicy>, LiliaFfiError> {
        let policies = self.inner.ts_list_policies()?;
        Ok(policies.into_iter().map(Into::into).collect())
    }

    /// Asynchronous binding of [`Database::ts_list_policies`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::ts_list_policies`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn ts_list_policies(
        &self,
    ) -> Result<Vec<FfiTimeSeriesLifecyclePolicy>, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let policies = db.ts_list_policies()?;
            Ok(policies.into_iter().map(Into::into).collect())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::ts_delete_policy`].
    ///
    /// # Errors
    /// Returns the error of [`Database::ts_delete_policy`], mapped to [`LiliaFfiError`].
    pub fn ts_delete_policy_sync(&self, series_pattern: &str) -> Result<bool, LiliaFfiError> {
        let deleted = self.inner.ts_delete_policy(series_pattern)?;
        Ok(deleted)
    }

    /// Asynchronous binding of [`Database::ts_delete_policy`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::ts_delete_policy`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn ts_delete_policy(&self, series_pattern: String) -> Result<bool, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let deleted = db.ts_delete_policy(&series_pattern)?;
            Ok(deleted)
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::ts_apply_retention`].
    ///
    /// # Errors
    /// Returns the error of [`Database::ts_apply_retention`], mapped to [`LiliaFfiError`].
    pub fn ts_apply_retention_sync(&self) -> Result<FfiTimeSeriesRetentionStats, LiliaFfiError> {
        let stats = self.inner.ts_apply_retention()?;
        Ok(stats.into())
    }

    /// Asynchronous binding of [`Database::ts_apply_retention`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::ts_apply_retention`], mapped to [`LiliaFfiError`],
    /// and [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn ts_apply_retention(&self) -> Result<FfiTimeSeriesRetentionStats, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let stats = db.ts_apply_retention()?;
            Ok(stats.into())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    // ==========================================
    // GEOFENCING & GPS TRACKS (Sync & Async)
    // ==========================================

    /// Synchronous binding of [`Database::geo_add_fence`].
    ///
    /// # Errors
    /// Returns the error of [`Database::geo_add_fence`], mapped to [`LiliaFfiError`].
    #[expect(
        clippy::needless_pass_by_value,
        reason = "UniFFI lifts optional arguments only into owned values"
    )]
    pub fn geo_add_fence_sync(
        &self,
        id: &str,
        name: &str,
        category: &str,
        polygon_json: &str,
        metadata: Option<String>,
    ) -> Result<(), LiliaFfiError> {
        self.inner
            .geo_add_fence(id, name, category, polygon_json, metadata.as_deref())?;
        Ok(())
    }

    /// Asynchronous binding of [`Database::geo_add_fence`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::geo_add_fence`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn geo_add_fence(
        &self,
        id: String,
        name: String,
        category: String,
        polygon_json: String,
        metadata: Option<String>,
    ) -> Result<(), LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            db.geo_add_fence(&id, &name, &category, &polygon_json, metadata.as_deref())?;
            Ok(())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::geo_remove_fence`].
    ///
    /// # Errors
    /// Returns the error of [`Database::geo_remove_fence`], mapped to [`LiliaFfiError`].
    pub fn geo_remove_fence_sync(&self, id: &str) -> Result<bool, LiliaFfiError> {
        let ok = self.inner.geo_remove_fence(id)?;
        Ok(ok)
    }

    /// Asynchronous binding of [`Database::geo_remove_fence`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::geo_remove_fence`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn geo_remove_fence(&self, id: String) -> Result<bool, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let ok = db.geo_remove_fence(&id)?;
            Ok(ok)
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::geo_contains_point`].
    ///
    /// # Errors
    /// Returns the error of [`Database::geo_contains_point`], mapped to [`LiliaFfiError`].
    pub fn geo_contains_point_sync(
        &self,
        polygon_json: &str,
        lon: f64,
        lat: f64,
    ) -> Result<bool, LiliaFfiError> {
        let inside = self.inner.geo_contains_point(polygon_json, lon, lat)?;
        Ok(inside)
    }

    /// Asynchronous binding of [`Database::geo_contains_point`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::geo_contains_point`], mapped to [`LiliaFfiError`],
    /// and [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn geo_contains_point(
        &self,
        polygon_json: String,
        lon: f64,
        lat: f64,
    ) -> Result<bool, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let inside = db.geo_contains_point(&polygon_json, lon, lat)?;
            Ok(inside)
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::geo_find_fences_for_point`].
    ///
    /// # Errors
    /// Returns the error of [`Database::geo_find_fences_for_point`], mapped to
    /// [`LiliaFfiError`].
    pub fn geo_find_fences_for_point_sync(
        &self,
        lon: f64,
        lat: f64,
    ) -> Result<Vec<FfiGeofenceMatch>, LiliaFfiError> {
        let matches = self.inner.geo_find_fences_for_point(lon, lat)?;
        Ok(matches.into_iter().map(Into::into).collect())
    }

    /// Asynchronous binding of [`Database::geo_find_fences_for_point`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::geo_find_fences_for_point`], mapped to
    /// [`LiliaFfiError`], and [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn geo_find_fences_for_point(
        &self,
        lon: f64,
        lat: f64,
    ) -> Result<Vec<FfiGeofenceMatch>, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let matches = db.geo_find_fences_for_point(lon, lat)?;
            Ok(matches.into_iter().map(Into::into).collect())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::geo_record_gps_points`].
    ///
    /// # Errors
    /// Returns the error of [`Database::geo_record_gps_points`], mapped to [`LiliaFfiError`].
    pub fn geo_record_gps_points_sync(
        &self,
        track_id: &str,
        points: Vec<FfiGpsPoint>,
    ) -> Result<Vec<FfiGeofenceMatch>, LiliaFfiError> {
        let core_pts: Vec<lilia_core::GpsPoint> = points.into_iter().map(Into::into).collect();
        let matches = self.inner.geo_record_gps_points(track_id, &core_pts)?;
        Ok(matches.into_iter().map(Into::into).collect())
    }

    /// Asynchronous binding of [`Database::geo_record_gps_points`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::geo_record_gps_points`], mapped to [`LiliaFfiError`],
    /// and [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn geo_record_gps_points(
        &self,
        track_id: String,
        points: Vec<FfiGpsPoint>,
    ) -> Result<Vec<FfiGeofenceMatch>, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let core_pts: Vec<lilia_core::GpsPoint> = points.into_iter().map(Into::into).collect();
            let matches = db.geo_record_gps_points(&track_id, &core_pts)?;
            Ok(matches.into_iter().map(Into::into).collect())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::geo_get_track_points`].
    ///
    /// # Errors
    /// Returns the error of [`Database::geo_get_track_points`], mapped to [`LiliaFfiError`].
    pub fn geo_get_track_points_sync(
        &self,
        track_id: &str,
        start_time: Option<i64>,
        end_time: Option<i64>,
    ) -> Result<Vec<FfiGpsPoint>, LiliaFfiError> {
        let pts = self
            .inner
            .geo_get_track_points(track_id, start_time, end_time)?;
        Ok(pts.into_iter().map(Into::into).collect())
    }

    /// Asynchronous binding of [`Database::geo_get_track_points`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::geo_get_track_points`], mapped to [`LiliaFfiError`],
    /// and [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn geo_get_track_points(
        &self,
        track_id: String,
        start_time: Option<i64>,
        end_time: Option<i64>,
    ) -> Result<Vec<FfiGpsPoint>, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let pts = db.geo_get_track_points(&track_id, start_time, end_time)?;
            Ok(pts.into_iter().map(Into::into).collect())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::geo_track_distance_meters`].
    ///
    /// # Errors
    /// Returns the error of [`Database::geo_track_distance_meters`], mapped to
    /// [`LiliaFfiError`].
    pub fn geo_track_distance_sync(&self, track_id: &str) -> Result<f64, LiliaFfiError> {
        let dist = self.inner.geo_track_distance_meters(track_id)?;
        Ok(dist)
    }

    /// Asynchronous binding of [`Database::geo_track_distance_meters`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::geo_track_distance_meters`], mapped to
    /// [`LiliaFfiError`], and [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn geo_track_distance(&self, track_id: String) -> Result<f64, LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let dist = db.geo_track_distance_meters(&track_id)?;
            Ok(dist)
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }

    /// Synchronous binding of [`Database::close`].
    ///
    /// # Errors
    /// Returns the error of [`Database::close`], mapped to [`LiliaFfiError`].
    pub fn close_sync(&self, timeout_ms: u64) -> Result<(), LiliaFfiError> {
        self.inner
            .close(std::time::Duration::from_millis(timeout_ms))?;
        Ok(())
    }

    /// Asynchronous binding of [`Database::close`], run on the blocking thread pool.
    ///
    /// # Errors
    /// Returns the error of [`Database::close`], mapped to [`LiliaFfiError`], and
    /// [`LiliaFfiError::Generic`] if the blocking task panics.
    pub async fn close(&self, timeout_ms: u64) -> Result<(), LiliaFfiError> {
        let db = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            db.close(std::time::Duration::from_millis(timeout_ms))?;
            Ok(())
        })
        .await
        .map_err(|e| LiliaFfiError::Generic(e.to_string()))?
    }
}
