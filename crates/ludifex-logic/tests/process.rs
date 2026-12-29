use ludifex_ext::PackId;
use ludifex_logic::{ChildSpec, LogicError, ProcessLogicHost, envelope_hex};
use ludifex_world::{ClientId, Command, Envelope, ScopeId};

const GUEST: &str = r#"
import json, os, sys
hex_cmd = os.environ.get("LUDIFEX_TEST_CMD", "")
mode = os.environ.get("LUDIFEX_TEST_MODE", "")
count = 0
for line in sys.stdin:
    try:
        msg = json.loads(line)
    except Exception:
        continue
    kind = msg.get("type")
    if kind == "initialize":
        if mode == "bad_handshake":
            print(json.dumps({"type": "bye"}), flush=True)
            continue
        print(json.dumps({"type": "hello", "name": msg.get("name")}), flush=True)
    elif kind == "call":
        count += 1
        commands = [hex_cmd] if hex_cmd else []
        if mode == "bad_cmd":
            commands = ["zz"]
        print(json.dumps({"type": "result", "id": msg.get("id"), "result": {"commands": commands, "count": count}}), flush=True)
"#;

fn command(scope: u64) -> Envelope {
    Envelope {
        issuer: ClientId(5),
        command: Command::RemoveScope {
            scope: ScopeId(scope),
        },
    }
}

fn spec(name: &str, argv: &[&str], env: &[(&str, &str)]) -> ChildSpec {
    let mut spec = ChildSpec::new(name, argv.iter().map(|arg| arg.to_string()));
    for (key, value) in env {
        spec = spec.with_env(*key, *value);
    }
    spec
}

fn python_spec(name: &str, cmd: &str, mode: &str) -> ChildSpec {
    spec(
        name,
        &["python3", "-c", GUEST],
        &[("LUDIFEX_TEST_CMD", cmd), ("LUDIFEX_TEST_MODE", mode)],
    )
}

#[test]
fn a_child_extension_keeps_state_and_emits_commands_each_tick() {
    let expected = command(9);
    let hex = envelope_hex(&expected);
    let mut host = ProcessLogicHost::new();
    let id = host
        .add(&python_spec("py-guest", &hex, ""))
        .expect("resident child handshake");
    assert_eq!(id, PackId::new("py-guest"));
    assert_eq!(host.extensions(), vec![PackId::new("py-guest")]);

    let first = host.tick(1, b"snapshot-1");
    assert!(first.errors.is_empty(), "{:?}", first.errors);
    assert_eq!(first.commands, vec![expected.clone()]);
    assert_eq!(first.runs.len(), 1);
    assert_eq!(first.runs[0].extension, PackId::new("py-guest"));
    assert_eq!(first.runs[0].snapshot_reads, 1);
    assert_eq!(first.runs[0].emit_calls, 1);

    let second = host.tick(2, b"snapshot-2");
    assert!(second.errors.is_empty(), "{:?}", second.errors);
    assert_eq!(second.commands, vec![expected]);
}

#[test]
fn a_child_with_a_bad_command_is_refused_and_other_children_keep_working() {
    let expected = command(4);
    let hex = envelope_hex(&expected);
    let mut host = ProcessLogicHost::new();
    host.add(&python_spec("liar", "bad", "bad_cmd"))
        .expect("liar handshake still succeeds");
    host.add(&python_spec("good", &hex, ""))
        .expect("good handshake");

    let report = host.tick(1, b"snapshot");
    assert_eq!(report.commands, vec![expected]);
    assert!(
        report
            .errors
            .iter()
            .any(|error| matches!(error, LogicError::MalformedCommand { extension, .. } if *extension == PackId::new("liar"))),
        "{:?}",
        report.errors
    );
    assert_eq!(report.runs.len(), 2);
    assert!(
        report
            .runs
            .iter()
            .any(|run| run.extension == PackId::new("good"))
    );
}

#[test]
fn spawn_and_handshake_failures_are_returned_not_panicked() {
    let mut host = ProcessLogicHost::new();
    let missing = spec("missing", &["/definitely/no/such/extension-binary"], &[]);
    assert!(matches!(
        host.add(&missing),
        Err(LogicError::Spawn { extension, .. }) if extension == PackId::new("missing")
    ));
    let handshake = python_spec("reject", "", "bad_handshake");
    assert!(matches!(
        host.add(&handshake),
        Err(LogicError::Handshake { extension, .. }) if extension == PackId::new("reject")
    ));
    assert!(host.extensions().is_empty());
}
