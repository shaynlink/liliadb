use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use lilia_core::{ErrorCode, LiliaError, Result};
use lilia_sqlite_native::{NativeConnection, NativeContext, NativeValue};

use crate::storage::{sql_count, sql_int, sql_u64, sql_u64_value};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WasmUdfConfig {
    pub memory_limit_bytes: usize,
    pub fuel_limit: u64,
    pub entry_point: Option<String>,
}

impl Default for WasmUdfConfig {
    fn default() -> Self {
        Self {
            memory_limit_bytes: 64 * 1024, // 64 KiB = 1 WebAssembly page
            fuel_limit: 500_000,           // 500,000 instructions per row
            entry_point: None,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WasmUdfInfo {
    pub name: String,
    pub memory_limit_bytes: usize,
    pub fuel_limit: u64,
    pub bytecode_len: usize,
    pub created_at: i64,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
struct UdfLimiter {
    memory_limit_bytes: usize,
}

#[cfg(not(target_arch = "wasm32"))]
impl wasmtime::ResourceLimiter for UdfLimiter {
    fn memory_growing(
        &mut self,
        _current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> std::result::Result<bool, wasmtime::Error> {
        Ok(desired <= self.memory_limit_bytes)
    }

    fn table_growing(
        &mut self,
        _current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> std::result::Result<bool, wasmtime::Error> {
        Ok(desired <= 100)
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
pub struct UdfStoreData {
    limiter: UdfLimiter,
}

#[cfg(not(target_arch = "wasm32"))]
pub struct RegisteredUdf {
    pub name: String,
    pub config: WasmUdfConfig,
    pub bytecode: Vec<u8>,
    pub created_at: i64,
    pub module: wasmtime::Module,
}

#[cfg(not(target_arch = "wasm32"))]
impl std::fmt::Debug for RegisteredUdf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RegisteredUdf")
            .field("name", &self.name)
            .field("config", &self.config)
            .field("bytecode_len", &self.bytecode.len())
            .field("created_at", &self.created_at)
            .finish_non_exhaustive()
    }
}

#[cfg(target_arch = "wasm32")]
#[derive(Debug)]
pub struct RegisteredUdf {
    pub name: String,
    pub config: WasmUdfConfig,
    pub bytecode: Vec<u8>,
    pub created_at: i64,
}

#[derive(Clone)]
pub struct WasmUdfRegistry {
    #[cfg(not(target_arch = "wasm32"))]
    engine: wasmtime::Engine,
    modules: Arc<RwLock<HashMap<String, Arc<RegisteredUdf>>>>,
}

impl std::fmt::Debug for WasmUdfRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WasmUdfRegistry")
            .field("count", &self.modules.read().map_or(0, |m| m.len()))
            .finish_non_exhaustive()
    }
}

impl Default for WasmUdfRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl WasmUdfRegistry {
    /// Creates an empty registry backed by a fuel-metered wasmtime engine.
    ///
    /// # Panics
    /// Panics if wasmtime rejects the fuel-metering configuration, which only
    /// happens on hosts without a supported code generator.
    #[must_use]
    pub fn new() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut config = wasmtime::Config::new();
            config.consume_fuel(true);
            let engine = wasmtime::Engine::new(&config).expect("valid wasmtime configuration");
            Self {
                engine,
                modules: Arc::new(RwLock::new(HashMap::new())),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            Self {
                modules: Arc::new(RwLock::new(HashMap::new())),
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn engine(&self) -> &wasmtime::Engine {
        &self.engine
    }

    /// Compiles `bytecode_or_wat` (WASM binary or WAT text) and registers it as `name`,
    /// replacing any UDF with the same name.
    ///
    /// # Errors
    /// Returns `ErrorCode::InvalidInput` if the module does not compile.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn register(
        &self,
        name: &str,
        bytecode_or_wat: &[u8],
        config: WasmUdfConfig,
        created_at: i64,
    ) -> Result<Arc<RegisteredUdf>> {
        let module = wasmtime::Module::new(&self.engine, bytecode_or_wat).map_err(|e| {
            LiliaError::new(
                ErrorCode::InvalidInput,
                format!("failed to compile wasm module for udf '{name}': {e}"),
                false,
            )
        })?;

        let entry = config.entry_point.as_deref().unwrap_or(name);
        if module.get_export(entry).is_none() {
            return Err(LiliaError::new(
                ErrorCode::InvalidInput,
                format!("wasm module does not export entry function '{entry}' for udf '{name}'"),
                false,
            ));
        }

        let registered = Arc::new(RegisteredUdf {
            name: name.to_string(),
            config,
            bytecode: bytecode_or_wat.to_vec(),
            created_at,
            module,
        });

        let mut lock = self
            .modules
            .write()
            .map_err(|_| LiliaError::new(ErrorCode::Storage, "registry lock poisoned", false))?;
        lock.insert(name.to_string(), Arc::clone(&registered));
        Ok(registered)
    }

    #[cfg(target_arch = "wasm32")]
    pub fn register(
        &self,
        _name: &str,
        _bytecode_or_wat: &[u8],
        _config: WasmUdfConfig,
        _created_at: i64,
    ) -> Result<Arc<RegisteredUdf>> {
        Err(LiliaError::new(
            ErrorCode::InvalidInput,
            "wasm udfs are not supported on wasm32 target",
            false,
        ))
    }

    #[must_use]
    pub fn unregister(&self, name: &str) -> Option<Arc<RegisteredUdf>> {
        let mut lock = self.modules.write().ok()?;
        lock.remove(name)
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<Arc<RegisteredUdf>> {
        let lock = self.modules.read().ok()?;
        lock.get(name).cloned()
    }

    #[must_use]
    pub fn list(&self) -> Vec<WasmUdfInfo> {
        let Ok(lock) = self.modules.read() else {
            return Vec::new();
        };
        lock.values()
            .map(|udf| WasmUdfInfo {
                name: udf.name.clone(),
                memory_limit_bytes: udf.config.memory_limit_bytes,
                fuel_limit: udf.config.fuel_limit,
                bytecode_len: udf.bytecode.len(),
                created_at: udf.created_at,
            })
            .collect()
    }

    /// Creates the `_lilia_wasm_udf` catalog table if it does not exist.
    ///
    /// # Errors
    /// Returns the SQLite error if the table cannot be created.
    pub fn init_catalog_table(conn: &NativeConnection) -> Result<()> {
        conn.exec(
            "CREATE TABLE IF NOT EXISTS _lilia_wasm_udf (
                name TEXT PRIMARY KEY,
                bytecode BLOB NOT NULL,
                memory_limit_bytes INTEGER NOT NULL,
                fuel_limit INTEGER NOT NULL,
                entry_point TEXT,
                created_at INTEGER NOT NULL
            );",
        )?;
        Ok(())
    }

    /// Persists `udf` in the catalog, replacing a previous entry with the same name.
    ///
    /// # Errors
    /// Returns the SQLite error if the catalog cannot be written.
    pub fn save_to_catalog(conn: &NativeConnection, udf: &RegisteredUdf) -> Result<()> {
        Self::init_catalog_table(conn)?;
        let mut stmt = conn.prepare(
            "INSERT OR REPLACE INTO _lilia_wasm_udf 
             (name, bytecode, memory_limit_bytes, fuel_limit, entry_point, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6);",
        )?;
        stmt.bind_text_static(1, &udf.name)?;
        stmt.bind_blob_static(2, &udf.bytecode)?;
        stmt.bind_int64(3, sql_int(udf.config.memory_limit_bytes))?;
        stmt.bind_int64(4, sql_u64(udf.config.fuel_limit))?;
        if let Some(ref ep) = udf.config.entry_point {
            stmt.bind_text_static(5, ep)?;
        } else {
            stmt.bind_null(5)?;
        }
        stmt.bind_int64(6, udf.created_at)?;
        stmt.step()?;
        Ok(())
    }

    /// Removes the catalog entry for `name`, if any.
    ///
    /// # Errors
    /// Returns the SQLite error if the catalog cannot be written.
    pub fn delete_from_catalog(conn: &NativeConnection, name: &str) -> Result<()> {
        Self::init_catalog_table(conn)?;
        let mut stmt = conn.prepare("DELETE FROM _lilia_wasm_udf WHERE name = ?1;")?;
        stmt.bind_text_static(1, name)?;
        stmt.step()?;
        Ok(())
    }

    /// Registers every UDF stored in the catalog and returns how many compiled.
    /// Entries that no longer compile are skipped.
    ///
    /// # Errors
    /// Returns the SQLite error if the catalog cannot be read.
    pub fn load_catalog(&self, conn: &NativeConnection) -> Result<usize> {
        Self::init_catalog_table(conn)?;
        let mut stmt = conn.prepare(
            "SELECT name, bytecode, memory_limit_bytes, fuel_limit, entry_point, created_at
             FROM _lilia_wasm_udf;",
        )?;

        let mut loaded = 0;
        while stmt.step()? {
            let name = stmt.column_text(0).to_string();
            let bytecode = stmt.column_blob(1).to_vec();
            let memory_limit_bytes = sql_count(stmt.column_int64(2));
            let fuel_limit = sql_u64_value(stmt.column_int64(3));
            let entry_point = if stmt.column_type(4) == lilia_sqlite_native::ffi::SQLITE_NULL {
                None
            } else {
                Some(stmt.column_text(4).to_string())
            };
            let created_at = stmt.column_int64(5);

            let config = WasmUdfConfig {
                memory_limit_bytes,
                fuel_limit,
                entry_point,
            };

            if self.register(&name, &bytecode, config, created_at).is_ok() {
                loaded += 1;
            }
        }
        Ok(loaded)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub struct WasmUdfCallContext {
    pub store: wasmtime::Store<UdfStoreData>,
    pub instance: wasmtime::Instance,
    pub func: wasmtime::Func,
    pub memory: Option<wasmtime::Memory>,
    pub fuel_limit: u64,
    pub alloc_fn: Option<wasmtime::TypedFunc<i32, i32>>,
    pub dealloc_fn: Option<wasmtime::TypedFunc<(i32, i32), ()>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl std::fmt::Debug for WasmUdfCallContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WasmUdfCallContext")
            .field("fuel_limit", &self.fuel_limit)
            .finish_non_exhaustive()
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl WasmUdfCallContext {
    /// Instantiates `registered` in a fresh fuel- and memory-limited store.
    ///
    /// # Errors
    /// Returns `ErrorCode::Storage` if the store or instance cannot be set up, and
    /// `ErrorCode::InvalidInput` if the module lacks its entry-point export.
    pub fn new(engine: &wasmtime::Engine, registered: &RegisteredUdf) -> Result<Self> {
        let limiter = UdfLimiter {
            memory_limit_bytes: registered.config.memory_limit_bytes,
        };
        let mut store = wasmtime::Store::new(engine, UdfStoreData { limiter });
        store.limiter(|s| &mut s.limiter);
        store.set_fuel(registered.config.fuel_limit).map_err(|e| {
            LiliaError::new(
                ErrorCode::Storage,
                format!("failed to set initial fuel: {e}"),
                false,
            )
        })?;

        // Zero host imports: pure computational enclave!
        let linker = wasmtime::Linker::new(engine);
        let instance = linker
            .instantiate(&mut store, &registered.module)
            .map_err(|e| {
                LiliaError::new(
                    ErrorCode::Storage,
                    format!("failed to instantiate wasm udf '{}': {e}", registered.name),
                    false,
                )
            })?;

        let entry = registered
            .config
            .entry_point
            .as_deref()
            .unwrap_or(&registered.name);
        let func = instance.get_func(&mut store, entry).ok_or_else(|| {
            LiliaError::new(
                ErrorCode::InvalidInput,
                format!("wasm udf missing export '{entry}'"),
                false,
            )
        })?;

        let memory = instance.get_memory(&mut store, "memory");
        let alloc_fn = instance
            .get_typed_func::<i32, i32>(&mut store, "lilia_alloc")
            .or_else(|_| instance.get_typed_func::<i32, i32>(&mut store, "alloc"))
            .or_else(|_| instance.get_typed_func::<i32, i32>(&mut store, "malloc"))
            .ok();

        let dealloc_fn = instance
            .get_typed_func::<(i32, i32), ()>(&mut store, "lilia_dealloc")
            .or_else(|_| instance.get_typed_func::<(i32, i32), ()>(&mut store, "dealloc"))
            .ok();

        Ok(Self {
            store,
            instance,
            func,
            memory,
            fuel_limit: registered.config.fuel_limit,
            alloc_fn,
            dealloc_fn,
        })
    }

    /// Calls the UDF with SQLite arguments and reports its result to `ctx`.
    ///
    /// The calling convention follows the export's signature:
    /// - numeric scalars passed in registers, one per SQL argument;
    /// - one string/blob as `(ptr: i32, len: i32)`, optionally returning a packed
    ///   `i64` of `(out_ptr << 32) | out_len`;
    /// - one string/blob with a host-allocated output buffer:
    ///   `(in_ptr, in_len, out_ptr, out_cap) -> out_len`.
    ///
    /// # Errors
    /// Returns an error if the fuel budget cannot be reset. Guest traps and ABI
    /// violations are reported to SQLite through `ctx` instead.
    pub fn invoke(&mut self, ctx: &NativeContext, user_args: &[NativeValue]) -> Result<()> {
        self.store
            .set_fuel(self.fuel_limit)
            .map_err(map_wasm_trap)?;

        let ty = self.func.ty(&self.store);
        let param_types: Vec<wasmtime::ValType> = ty.params().collect();
        let result_types: Vec<wasmtime::ValType> = ty.results().collect();
        let all_i32 = param_types
            .iter()
            .all(|t| matches!(t, wasmtime::ValType::I32));

        let outcome = match (param_types.len(), user_args) {
            (count, args) if count == args.len() && param_types.iter().all(is_numerical_type) => {
                self.call_numeric(&param_types, args, result_types.len())
            }
            (2, [arg]) if all_i32 => self.call_packed_bytes(arg, &result_types),
            (4, [arg]) if all_i32 => self.call_buffered_bytes(arg),
            (count, args) => Err(format!(
                "wasm udf signature mismatch: expected {count} params, got {}",
                args.len()
            )),
        };
        match outcome {
            Ok(output) => output.report(ctx),
            Err(message) => ctx.set_result_error(&message),
        }
        Ok(())
    }

    /// Passes numeric SQL arguments directly in registers.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "SQLite REAL is f64; an f32 parameter receives the nearest f32, as any WASM host does"
    )]
    fn call_numeric(
        &mut self,
        param_types: &[wasmtime::ValType],
        args: &[NativeValue],
        result_count: usize,
    ) -> std::result::Result<UdfOutput, String> {
        let mut params = Vec::with_capacity(param_types.len());
        for (index, (arg, param_ty)) in args.iter().zip(param_types).enumerate() {
            params.push(match param_ty {
                wasmtime::ValType::F64 => wasmtime::Val::F64(arg.as_double().to_bits()),
                wasmtime::ValType::F32 => wasmtime::Val::F32((arg.as_double() as f32).to_bits()),
                wasmtime::ValType::I64 => wasmtime::Val::I64(arg.as_int64()),
                wasmtime::ValType::I32 => {
                    let value = i32::try_from(arg.as_int64()).map_err(|_| {
                        format!(
                            "wasm udf argument {} does not fit in an i32 parameter",
                            index + 1
                        )
                    })?;
                    wasmtime::Val::I32(value)
                }
                other => return Err(format!("unsupported wasm udf parameter type {other}")),
            });
        }
        let mut results = vec![wasmtime::Val::I32(0); result_count];
        self.func
            .call(&mut self.store, &params, &mut results)
            .map_err(|trap| map_wasm_trap(trap).to_string())?;
        Ok(UdfOutput::Values(results))
    }

    /// Passes one string/blob as `(ptr, len)`. An `i64` result is read as a packed
    /// `(out_ptr << 32) | out_len` guest buffer when both halves are non-zero.
    fn call_packed_bytes(
        &mut self,
        arg: &NativeValue,
        result_types: &[wasmtime::ValType],
    ) -> std::result::Result<UdfOutput, String> {
        let (in_ptr, in_len) = self.copy_into_guest(native_bytes(arg))?;
        let mut results = vec![wasmtime::Val::I64(0); result_types.len()];
        let call = self.func.call(
            &mut self.store,
            &[wasmtime::Val::I32(in_ptr), wasmtime::Val::I32(in_len)],
            &mut results,
        );
        self.guest_free(in_ptr, in_len);
        call.map_err(|trap| map_wasm_trap(trap).to_string())?;

        if let [wasmtime::Val::I64(packed)] = results[..] {
            let [p0, p1, p2, p3, l0, l1, l2, l3] = packed.to_be_bytes();
            let out_ptr = u32::from_be_bytes([p0, p1, p2, p3]);
            let out_len = u32::from_be_bytes([l0, l1, l2, l3]);
            if out_ptr > 0 && out_len > 0 {
                let output = self.read_guest(out_ptr, out_len);
                self.guest_free(out_ptr.cast_signed(), out_len.cast_signed());
                return output.map(UdfOutput::Bytes);
            }
        }
        Ok(UdfOutput::Values(results))
    }

    /// Passes one string/blob plus a host-allocated output buffer of
    /// `in_len + 256` bytes; the export returns the number of bytes written.
    fn call_buffered_bytes(&mut self, arg: &NativeValue) -> std::result::Result<UdfOutput, String> {
        let (in_ptr, in_len) = self.copy_into_guest(native_bytes(arg))?;
        let Some(out_cap) = in_len.checked_add(256) else {
            self.guest_free(in_ptr, in_len);
            return Err("wasm udf input is too large for an output buffer".to_string());
        };
        let out_ptr = match self.guest_alloc(out_cap) {
            Ok(ptr) => ptr,
            Err(message) => {
                self.guest_free(in_ptr, in_len);
                return Err(message);
            }
        };

        let mut results = [wasmtime::Val::I32(0)];
        let call = self.func.call(
            &mut self.store,
            &[
                wasmtime::Val::I32(in_ptr),
                wasmtime::Val::I32(in_len),
                wasmtime::Val::I32(out_ptr),
                wasmtime::Val::I32(out_cap),
            ],
            &mut results,
        );
        let output = call
            .map_err(|trap| map_wasm_trap(trap).to_string())
            .and_then(|()| {
                let out_len = match results[0] {
                    wasmtime::Val::I32(len) => u32::try_from(len).unwrap_or(0),
                    _ => 0,
                };
                if out_len > out_cap.cast_unsigned() {
                    return Err("wasm udf output length exceeded capacity".to_string());
                }
                self.read_guest(out_ptr.cast_unsigned(), out_len)
            });
        self.guest_free(in_ptr, in_len);
        self.guest_free(out_ptr, out_cap);
        output.map(UdfOutput::Bytes)
    }

    /// Allocates `len` bytes in guest memory and returns the guest pointer.
    fn guest_alloc(&mut self, len: i32) -> std::result::Result<i32, String> {
        let Some(alloc) = &self.alloc_fn else {
            return Err("wasm udf requires an exported memory allocator (alloc/lilia_alloc) for string/blob arguments".to_string());
        };
        match alloc.call(&mut self.store, len) {
            Ok(ptr) if ptr > 0 => Ok(ptr),
            _ => Err("wasm guest memory allocation failed".to_string()),
        }
    }

    /// Releases a guest buffer when the module exports a deallocator. Release
    /// failures are ignored: the store is discarded with the call context anyway.
    fn guest_free(&mut self, ptr: i32, len: i32) {
        if let Some(dealloc) = &self.dealloc_fn {
            dealloc.call(&mut self.store, (ptr, len)).ok();
        }
    }

    /// Allocates a guest buffer and copies `bytes` into it, returning `(ptr, len)`.
    fn copy_into_guest(&mut self, bytes: &[u8]) -> std::result::Result<(i32, i32), String> {
        let len = i32::try_from(bytes.len())
            .map_err(|_| "wasm udf argument exceeds 2 GiB".to_string())?;
        let ptr = self.guest_alloc(len)?;
        let Some(memory) = self.memory else {
            self.guest_free(ptr, len);
            return Err("wasm udf missing linear memory export".to_string());
        };
        if let Err(e) = memory.write(&mut self.store, guest_offset(ptr.cast_unsigned()), bytes) {
            self.guest_free(ptr, len);
            return Err(format!("wasm memory write error: {e}"));
        }
        Ok((ptr, len))
    }

    /// Copies `len` bytes out of guest memory starting at `ptr`.
    fn read_guest(&self, ptr: u32, len: u32) -> std::result::Result<Vec<u8>, String> {
        let Some(memory) = self.memory else {
            return Err("wasm udf missing linear memory export".to_string());
        };
        let mut buf = vec![0u8; guest_offset(len)];
        memory
            .read(&self.store, guest_offset(ptr), &mut buf)
            .map_err(|e| format!("wasm memory read error: {e}"))?;
        Ok(buf)
    }
}

/// What a UDF call produced: raw return values, or bytes read from guest memory.
#[cfg(not(target_arch = "wasm32"))]
enum UdfOutput {
    Values(Vec<wasmtime::Val>),
    Bytes(Vec<u8>),
}

#[cfg(not(target_arch = "wasm32"))]
impl UdfOutput {
    fn report(self, ctx: &NativeContext) {
        match self {
            Self::Values(values) => set_native_result(ctx, &values),
            Self::Bytes(bytes) => match std::str::from_utf8(&bytes) {
                Ok(text) => ctx.set_result_text(text),
                Err(_) => ctx.set_result_blob(&bytes),
            },
        }
    }
}

/// Bytes of a string or blob SQL argument.
#[cfg(not(target_arch = "wasm32"))]
fn native_bytes(arg: &NativeValue) -> &[u8] {
    if arg.is_blob() {
        arg.as_blob()
    } else {
        arg.as_text().as_bytes()
    }
}

/// Host offset of a wasm32 guest address or length (always fits: `usize` is at least 32 bits).
#[cfg(not(target_arch = "wasm32"))]
fn guest_offset(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

#[cfg(not(target_arch = "wasm32"))]
fn is_numerical_type(ty: &wasmtime::ValType) -> bool {
    matches!(
        ty,
        wasmtime::ValType::I32
            | wasmtime::ValType::I64
            | wasmtime::ValType::F32
            | wasmtime::ValType::F64
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn set_native_result(ctx: &NativeContext, results: &[wasmtime::Val]) {
    if results.is_empty() {
        ctx.set_result_null();
        return;
    }
    match results[0] {
        wasmtime::Val::F64(bits) => ctx.set_result_double(f64::from_bits(bits)),
        wasmtime::Val::F32(bits) => ctx.set_result_double(f64::from(f32::from_bits(bits))),
        wasmtime::Val::I64(v) => ctx.set_result_int64(v),
        wasmtime::Val::I32(v) => ctx.set_result_int64(i64::from(v)),
        _ => ctx.set_result_null(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn map_wasm_trap<E: std::fmt::Display + std::fmt::Debug>(err: E) -> LiliaError {
    let debug_msg = format!("{err:?}");
    let display_msg = format!("{err}");
    let full = format!("{display_msg} {debug_msg}").to_lowercase();
    if full.contains("fuel") {
        LiliaError::new(
            ErrorCode::Timeout,
            format!("wasm execution fuel exhausted: {display_msg}"),
            false,
        )
    } else if full.contains("out of bounds")
        || full.contains("memory")
        || full.contains("memoryoutofbounds")
    {
        LiliaError::new(
            ErrorCode::Corrupt,
            format!("wasm memory trap: {display_msg}"),
            false,
        )
    } else {
        LiliaError::new(
            ErrorCode::Storage,
            format!("wasm trap: {display_msg}"),
            false,
        )
    }
}
