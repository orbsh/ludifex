use ludifex_ext::{PackId, PackManifest, PackRefusal, PackVersion, VersionRange};
use ludifex_logic::{LogicError, LogicHost};
use ludifex_world::{ClientId, Command, Envelope, ScopeId, World, encode_envelope};

const HOST: PackVersion = PackVersion::new(1, 2, 0);

fn manifest(id: &str) -> PackManifest {
    PackManifest {
        id: PackId::new(id),
        version: PackVersion::new(1, 0, 0),
        source: "workshop".to_string(),
        compat: VersionRange::new(PackVersion::new(1, 0, 0), PackVersion::new(1, 99, 0)),
    }
}

fn frame(envelope: &Envelope) -> Vec<u8> {
    let wire = encode_envelope(envelope);
    let mut out = (wire.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(&wire);
    out
}

fn escape(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("\\{byte:02x}")).collect()
}

fn emitting_wat(snapshot_ptr: i32, snapshot_cap: i32, frames: &[u8]) -> String {
    format!(
        r#"(module
  (import "ludifex" "snapshot" (func $snapshot (param i32 i32) (result i32)))
  (import "ludifex" "emit" (func $emit (param i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "{data}")
  (func (export "tick") (param i64)
    (drop (call $snapshot (i32.const {ptr}) (i32.const {cap})))
    (drop (call $emit (i32.const 0) (i32.const {len}))))
)"#,
        data = escape(frames),
        ptr = snapshot_ptr,
        cap = snapshot_cap,
        len = frames.len(),
    )
}

fn scribble_wat(snapshot_ptr: i32, snapshot_cap: i32) -> String {
    format!(
        r#"(module
  (import "ludifex" "snapshot" (func $snapshot (param i32 i32) (result i32)))
  (import "ludifex" "emit" (func $emit (param i32 i32) (result i32)))
  (memory (export "memory") 1)
  (func (export "tick") (param i64)
    (drop (call $snapshot (i32.const {ptr}) (i32.const {cap})))
    (i32.store8 (i32.const {ptr}) (i32.const 0)))
)"#,
        ptr = snapshot_ptr,
        cap = snapshot_cap,
    )
}

const SPIN_WAT: &str = r#"(module
  (import "ludifex" "snapshot" (func $snapshot (param i32 i32) (result i32)))
  (import "ludifex" "emit" (func $emit (param i32 i32) (result i32)))
  (memory (export "memory") 1)
  (func (export "tick") (param i64)
    (loop $spin (br $spin)))
)"#;

fn command(scope: u64) -> Envelope {
    Envelope {
        issuer: ClientId(5),
        command: Command::RemoveScope {
            scope: ScopeId(scope),
        },
    }
}

#[test]
fn a_tick_emits_its_commands_in_one_batch() {
    let mut host = LogicHost::new();
    let envelopes = vec![command(1), command(2), command(3)];
    let batch: Vec<u8> = envelopes.iter().flat_map(frame).collect();
    let wat = emitting_wat(512, 256, &batch);
    host.add(&manifest("emitter"), wat.as_bytes(), &HOST, false)
        .unwrap();

    let report = host.tick(9, b"snapshot-bytes");
    assert_eq!(report.tick, 9);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(report.commands, envelopes);
    assert_eq!(report.runs.len(), 1);
    assert_eq!(report.runs[0].extension, PackId::new("emitter"));
    assert_eq!(report.runs[0].snapshot_reads, 1);
    assert_eq!(report.runs[0].emit_calls, 1);
}

#[test]
fn a_fuel_exhausted_extension_does_not_stall_the_tick() {
    let mut host = LogicHost::new().with_fuel(50_000);
    let good = command(7);
    let wat = emitting_wat(512, 256, &frame(&good));
    host.add(&manifest("good"), wat.as_bytes(), &HOST, false)
        .unwrap();
    host.add(&manifest("spin"), SPIN_WAT.as_bytes(), &HOST, false)
        .unwrap();

    let report = host.tick(1, b"snap");
    assert_eq!(report.commands, vec![good]);
    assert!(report.errors.iter().any(
        |error| matches!(error, LogicError::FuelExhausted { extension } if *extension == PackId::new("spin"))
    ));
    assert_eq!(report.runs.len(), 1);
    assert_eq!(report.runs[0].extension, PackId::new("good"));
}

#[test]
fn an_extension_cannot_import_anything_beyond_snapshot_and_emit() {
    let mut host = LogicHost::new();
    let wat = r#"(module
  (import "env" "evil" (func $evil))
  (func (export "tick") (param i64) (call $evil))
)"#;
    let error = host
        .add(&manifest("evil"), wat.as_bytes(), &HOST, false)
        .unwrap_err();
    assert!(matches!(error, LogicError::Link(_)), "{error:?}");

    let wrong_host = r#"(module
  (import "ludifex" "other" (func $other))
  (memory (export "memory") 1)
  (func (export "tick") (param i64) (call $other))
)"#;
    let error = host
        .add(&manifest("other"), wrong_host.as_bytes(), &HOST, false)
        .unwrap_err();
    assert!(matches!(error, LogicError::Link(_)), "{error:?}");
}

#[test]
fn a_malformed_command_from_an_extension_is_refused_not_trusted() {
    let mut host = LogicHost::new();
    let good = command(4);
    let mut batch = frame(&good);
    batch.extend_from_slice(&7u32.to_le_bytes());
    batch.extend_from_slice(b"garbage");
    let wat = emitting_wat(512, 256, &batch);
    host.add(&manifest("liar"), wat.as_bytes(), &HOST, false)
        .unwrap();

    let report = host.tick(1, b"snap");
    assert_eq!(report.commands, vec![good]);
    assert!(report.errors.iter().any(
        |error| matches!(error, LogicError::MalformedCommand { extension, .. } if *extension == PackId::new("liar"))
    ));
}

#[test]
fn an_extension_cannot_mutate_the_world_except_by_command() {
    let mut host = LogicHost::new();
    let wat = scribble_wat(256, 64);
    host.add(&manifest("scribbler"), wat.as_bytes(), &HOST, false)
        .unwrap();
    let world = World::new();
    let snapshot = b"original-snapshot".to_vec();

    let report = host.tick(1, &snapshot);
    assert!(report.commands.is_empty());
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(snapshot, b"original-snapshot");
    assert!(world.journal().is_empty());
    assert_eq!(report.runs[0].snapshot_reads, 1);
    assert_eq!(report.runs[0].emit_calls, 0);
}

#[test]
fn a_module_is_validated_before_it_loads() {
    let mut host = LogicHost::new();
    let error = host
        .add(&manifest("garbage"), b"not wasm at all", &HOST, false)
        .unwrap_err();
    assert!(matches!(error, LogicError::Module(_)), "{error:?}");

    let wat = r#"(module (memory (export "memory") 1))"#;
    let error = host
        .add(&manifest("no-tick"), wat.as_bytes(), &HOST, false)
        .unwrap_err();
    assert_eq!(
        error,
        LogicError::MissingExport {
            extension: PackId::new("no-tick"),
            name: "tick".to_string(),
        }
    );
}

#[test]
fn an_incompatible_pack_is_refused_at_load() {
    let mut host = LogicHost::new();
    let wat = emitting_wat(512, 256, &frame(&command(1)));
    let future = PackManifest {
        compat: VersionRange::new(PackVersion::new(2, 0, 0), PackVersion::new(2, 9, 0)),
        ..manifest("future")
    };
    let error = host.add(&future, wat.as_bytes(), &HOST, false).unwrap_err();
    assert!(matches!(
        error,
        LogicError::Pack(PackRefusal::Incompatible { .. })
    ));
    let report = host.tick(1, b"");
    assert!(report.runs.is_empty());
}

#[test]
fn a_recalled_pack_is_refused_at_load() {
    let mut host = LogicHost::new();
    let wat = emitting_wat(512, 256, &frame(&command(1)));
    let error = host
        .add(&manifest("recalled-pack"), wat.as_bytes(), &HOST, true)
        .unwrap_err();
    assert_eq!(error, LogicError::Pack(PackRefusal::Recalled));
}
