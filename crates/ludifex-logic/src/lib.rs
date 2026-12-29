//! Wasm logic extension host on the command bus.
//!
//! A logic extension is a Wasm module admitted through the same pack contract
//! as a content pack. It sees exactly two host imports: `ludifex.snapshot`,
//! which copies the tick's snapshot bytes into guest memory once per tick, and
//! `ludifex.emit`, which records a byte range in guest memory as this tick's
//! batch of command envelopes. The host never hands out world state and never
//! mutates the world: decoded envelopes go to the caller, which applies them
//! through the same authority check as every other command.
//!
//! The guest is loaded from validated Wasm bytes (`Module::new`); there is no
//! unsafe precompiled-module deserialize path. Each tick the guest gets a fuel
//! budget; a guest that runs out is stopped as `LogicError::FuelExhausted` and
//! the tick continues with the other extensions.

use std::sync::Arc;

pub mod child;
pub use child::{ChildSpec, ProcessLogicHost, envelope_hex};

use ludifex_ext::{PackId, PackManifest, PackRefusal, PackVersion, admit};
use ludifex_world::{Envelope, decode_envelope};
use thiserror::Error;
use wasmtime::{Caller, Config, Engine, Extern, Linker, Memory, Module, Store, Trap, TypedFunc};

/// Why a logic extension could not be loaded or a tick failed for it.
#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum LogicError {
    #[error("pack refused: {0:?}")]
    Pack(PackRefusal),
    #[error("module rejected: {0}")]
    Module(String),
    #[error("link failed: {0}")]
    Link(String),
    #[error("extension {extension} is missing the export {name}")]
    MissingExport { extension: PackId, name: String },
    #[error("extension {extension} exhausted its fuel")]
    FuelExhausted { extension: PackId },
    #[error("extension {extension} trapped: {message}")]
    Trap { extension: PackId, message: String },
    #[error("extension {extension} emitted a malformed command: {message}")]
    MalformedCommand { extension: PackId, message: String },
    #[error("child extension {extension} failed to spawn: {message}")]
    Spawn { extension: PackId, message: String },
    #[error("child extension {extension} handshake failed: {message}")]
    Handshake { extension: PackId, message: String },
    #[error("child extension {extension} io error: {message}")]
    Io { extension: PackId, message: String },
    #[error("child extension {extension} protocol error: {message}")]
    Protocol { extension: PackId, message: String },
}

/// What one tick of the host produced.
#[derive(Debug, Clone, PartialEq)]
pub struct TickReport {
    pub tick: u64,
    pub commands: Vec<Envelope>,
    pub errors: Vec<LogicError>,
    pub runs: Vec<RunStat>,
}

/// The per-tick exchange counts of one extension: one snapshot read and one
/// emit batch are the contract; the numbers are here so tests and telemetry
/// can assert it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunStat {
    pub extension: PackId,
    pub snapshot_reads: u32,
    pub emit_calls: u32,
}

#[derive(Default)]
struct ExtensionState {
    snapshot: Arc<Vec<u8>>,
    snapshot_reads: u32,
    emit_ranges: Vec<(usize, usize)>,
    emit_calls: u32,
}

struct LogicExtension {
    id: PackId,
    store: Store<ExtensionState>,
    tick: TypedFunc<i64, ()>,
    memory: Memory,
}

/// The host: an engine, the two-import linker and the loaded extensions.
///
/// Extensions are compiled from validated Wasm (`Module::new`) at load; WAT
/// text is accepted too. The host is single-threaded (`Store` per extension)
/// and deterministic: fuel bounds every tick.
pub struct LogicHost {
    engine: Engine,
    linker: Linker<ExtensionState>,
    extensions: Vec<LogicExtension>,
    fuel_per_tick: u64,
}

impl Default for LogicHost {
    fn default() -> Self {
        Self::new()
    }
}

impl LogicHost {
    pub fn new() -> Self {
        let mut config = Config::new();
        config.consume_fuel(true);
        let engine = Engine::new(&config).expect("a wasmtime engine with fuel consumption");
        let mut linker = Linker::new(&engine);
        linker
            .func_wrap("ludifex", "snapshot", snapshot_import)
            .expect("snapshot import is unique");
        linker
            .func_wrap("ludifex", "emit", emit_import)
            .expect("emit import is unique");
        Self {
            engine,
            linker,
            extensions: Vec::new(),
            fuel_per_tick: 1_000_000,
        }
    }

    /// Sets the fuel budget of one extension for one tick.
    pub fn with_fuel(mut self, fuel: u64) -> Self {
        self.fuel_per_tick = fuel;
        self
    }

    /// Admits the pack and loads the module from validated Wasm bytes (WAT
    /// text is accepted). Only `ludifex.snapshot` and `ludifex.emit` are in the
    /// linker, so any other import fails the link here.
    pub fn add(
        &mut self,
        manifest: &PackManifest,
        wasm: &[u8],
        host_version: &PackVersion,
        recalled: bool,
    ) -> Result<PackId, LogicError> {
        admit(manifest, host_version, recalled).map_err(LogicError::Pack)?;
        let id = manifest.id.clone();
        let module = Module::new(&self.engine, wasm)
            .map_err(|error| LogicError::Module(error.to_string()))?;
        let mut store = Store::new(&self.engine, ExtensionState::default());
        let instance = self
            .linker
            .instantiate(&mut store, &module)
            .map_err(|error| LogicError::Link(error.to_string()))?;
        let memory =
            instance
                .get_memory(&mut store, "memory")
                .ok_or_else(|| LogicError::MissingExport {
                    extension: id.clone(),
                    name: "memory".to_string(),
                })?;
        let tick = instance
            .get_typed_func::<i64, ()>(&mut store, "tick")
            .map_err(|_| LogicError::MissingExport {
                extension: id.clone(),
                name: "tick".to_string(),
            })?;
        self.extensions.push(LogicExtension {
            id: id.clone(),
            store,
            tick,
            memory,
        });
        Ok(id)
    }

    /// Runs one tick: every live extension gets the snapshot once, may hand
    /// back one batch of command envelopes, and gets its own fuel budget. An
    /// exhausted or trapping extension is recorded in `errors` and does not
    /// stall the others.
    pub fn tick(&mut self, tick: u64, snapshot: &[u8]) -> TickReport {
        let snapshot = Arc::new(snapshot.to_vec());
        let mut commands = Vec::new();
        let mut errors = Vec::new();
        let mut runs = Vec::new();
        for extension in &mut self.extensions {
            {
                let state = extension.store.data_mut();
                state.snapshot = Arc::clone(&snapshot);
                state.snapshot_reads = 0;
                state.emit_ranges.clear();
                state.emit_calls = 0;
            }
            if let Err(error) = extension.store.set_fuel(self.fuel_per_tick) {
                errors.push(LogicError::Trap {
                    extension: extension.id.clone(),
                    message: error.to_string(),
                });
                continue;
            }
            if let Err(error) = extension.tick.call(&mut extension.store, tick as i64) {
                if error.downcast_ref::<Trap>() == Some(&Trap::OutOfFuel) {
                    errors.push(LogicError::FuelExhausted {
                        extension: extension.id.clone(),
                    });
                } else {
                    errors.push(LogicError::Trap {
                        extension: extension.id.clone(),
                        message: error.to_string(),
                    });
                }
                continue;
            }
            let (snapshot_reads, emit_calls, ranges) = {
                let state = extension.store.data_mut();
                (
                    state.snapshot_reads,
                    state.emit_calls,
                    std::mem::take(&mut state.emit_ranges),
                )
            };
            {
                let memory = extension.memory.data(&extension.store);
                for (ptr, len) in ranges {
                    let Some(frame) = memory.get(ptr..ptr.saturating_add(len)) else {
                        errors.push(LogicError::MalformedCommand {
                            extension: extension.id.clone(),
                            message: "emit range lies outside guest memory".to_string(),
                        });
                        continue;
                    };
                    let (decoded, mut failures) = decode_batch(frame, &extension.id);
                    commands.extend(decoded);
                    errors.append(&mut failures);
                }
            }
            runs.push(RunStat {
                extension: extension.id.clone(),
                snapshot_reads,
                emit_calls,
            });
        }
        TickReport {
            tick,
            commands,
            errors,
            runs,
        }
    }
}

fn snapshot_import(mut caller: Caller<'_, ExtensionState>, ptr: i32, cap: i32) -> i32 {
    let (Ok(ptr), Ok(cap)) = (usize::try_from(ptr), usize::try_from(cap)) else {
        return -1;
    };
    let Some(Extern::Memory(memory)) = caller.get_export("memory") else {
        return -1;
    };
    let snapshot = Arc::clone(&caller.data().snapshot);
    if snapshot.len() > cap {
        return -1;
    }
    let Some(end) = ptr.checked_add(snapshot.len()) else {
        return -1;
    };
    {
        let data = memory.data_mut(&mut caller);
        let Some(slot) = data.get_mut(ptr..end) else {
            return -1;
        };
        slot.copy_from_slice(&snapshot);
    }
    caller.data_mut().snapshot_reads += 1;
    snapshot.len() as i32
}

fn emit_import(mut caller: Caller<'_, ExtensionState>, ptr: i32, len: i32) -> i32 {
    let (Ok(ptr), Ok(len)) = (usize::try_from(ptr), usize::try_from(len)) else {
        return -1;
    };
    let Some(end) = ptr.checked_add(len) else {
        return -1;
    };
    let fits = match caller.get_export("memory") {
        Some(Extern::Memory(memory)) => end <= memory.data(&caller).len(),
        _ => false,
    };
    if !fits {
        return -1;
    }
    let state = caller.data_mut();
    state.emit_ranges.push((ptr, len));
    state.emit_calls += 1;
    len as i32
}

/// Decodes a batch of frames: each frame is `[u32 little-endian length][command
/// envelope bytes]`. A bad frame is recorded and skipped; good frames survive.
fn decode_batch(batch: &[u8], extension: &PackId) -> (Vec<Envelope>, Vec<LogicError>) {
    let mut commands = Vec::new();
    let mut errors = Vec::new();
    let mut cursor = 0;
    while cursor < batch.len() {
        if batch.len() - cursor < 4 {
            errors.push(LogicError::MalformedCommand {
                extension: extension.clone(),
                message: "truncated frame length".to_string(),
            });
            break;
        }
        let len = u32::from_le_bytes([
            batch[cursor],
            batch[cursor + 1],
            batch[cursor + 2],
            batch[cursor + 3],
        ]) as usize;
        cursor += 4;
        if batch.len() - cursor < len {
            errors.push(LogicError::MalformedCommand {
                extension: extension.clone(),
                message: "truncated frame payload".to_string(),
            });
            break;
        }
        let frame = &batch[cursor..cursor + len];
        cursor += len;
        match decode_envelope(frame) {
            Ok(envelope) => commands.push(envelope),
            Err(error) => errors.push(LogicError::MalformedCommand {
                extension: extension.clone(),
                message: error.to_string(),
            }),
        }
    }
    (commands, errors)
}
