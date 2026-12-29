//! Induction-shaped resident stdio child carrier for logic extensions.
//!
//! Where [`crate::LogicHost`] runs sandboxed Wasm inside the process, this host
//! declares an executable, spawns it once, performs the `initialize` / `hello`
//! handshake and then exchanges one `call` / `result` tick frame per tick over
//! stdin/stdout JSON lines — the same frame vocabulary skiff's induction child
//! host uses (`initialize`, `hello`, `call`, `result`), trimmed to the tick
//! exchange ludifex needs:
//!
//! - host → guest `{"type":"initialize","name":"<id>","protocol":1}`
//! - guest → host `{"type":"hello","name":"<id>"}`
//! - host → guest `{"type":"call","id":<n>,"method":"tick","args":{"tick":<u64>,"snapshot":"<hex>"}}`
//! - guest → host `{"type":"result","id":<n>,"result":{"commands":["<hex envelope>", …]}}`
//!
//! Envelope bytes are the same postcard `Envelope` wire bytes the Wasm host
//! decodes, hex-encoded in JSON so the pipe stays line-oriented. The child is
//! resident: it keeps its own state and memory across ticks, unlike a spawn
//! per tick. Its lifetime is tied to the host (`kill` on error/drop).
//!
//! Unlike the Wasm host there is no fuel budget and the current exchange is a
//! synchronous line round-trip; a stalled guest blocks the tick. The host
//! records `snapshot_reads: 1` and `emit_calls: 1` per successful exchange.

use std::io::{BufRead, BufReader, BufWriter, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use ludifex_ext::PackId;
use ludifex_world::{Envelope, decode_envelope};
use serde_json::{Value, json};

use crate::{LogicError, RunStat, TickReport};

/// Declaration of one resident stdio logic extension.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildSpec {
    pub name: String,
    pub argv: Vec<String>,
    pub env: Vec<(String, String)>,
}

impl ChildSpec {
    pub fn new(name: impl Into<String>, argv: impl IntoIterator<Item = String>) -> Self {
        Self {
            name: name.into(),
            argv: argv.into_iter().collect(),
            env: Vec::new(),
        }
    }

    pub fn executable(name: impl Into<String>, path: impl Into<String>) -> Self {
        Self::new(name, [path.into()])
    }

    pub fn with_env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }
}

struct ChildGuest {
    id: PackId,
    child: Child,
    stdin: BufWriter<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    alive: bool,
}

impl Drop for ChildGuest {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Host for resident stdio child logic extensions (induction-style carrier).
#[derive(Default)]
pub struct ProcessLogicHost {
    guests: Vec<ChildGuest>,
    next_request: u64,
}

impl ProcessLogicHost {
    pub fn new() -> Self {
        Self::default()
    }

    /// Spawns the declared executable, performs `initialize`/`hello` and keeps
    /// the child resident for future ticks.
    pub fn add(&mut self, spec: &ChildSpec) -> Result<PackId, LogicError> {
        let id = PackId::new(&spec.name);
        if self.guests.iter().any(|guest| guest.id == id) {
            return Err(LogicError::Protocol {
                extension: id,
                message: "duplicate child extension name".to_string(),
            });
        }
        let Some((program, args)) = spec.argv.split_first() else {
            return Err(LogicError::Spawn {
                extension: id,
                message: "empty extension argv".to_string(),
            });
        };
        let mut command = Command::new(program);
        command
            .args(args)
            .envs(spec.env.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        let mut child = command.spawn().map_err(|error| LogicError::Spawn {
            extension: id.clone(),
            message: error.to_string(),
        })?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(LogicError::Spawn {
                extension: id,
                message: "child produced no stdio pipes".to_string(),
            });
        };
        let mut stdin = BufWriter::new(stdin);
        let mut stdout = BufReader::new(stdout);
        let hello = json!({
            "type": "initialize",
            "name": spec.name,
            "protocol": 1,
            "carrier": "induction-child",
        });
        if let Err(error) = write_frame(&mut stdin, &hello) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(LogicError::Io {
                extension: id,
                message: error.to_string(),
            });
        }
        let reply = read_frame(&mut stdout).map_err(|error| {
            let _ = child.kill();
            let _ = child.wait();
            LogicError::Handshake {
                extension: id.clone(),
                message: error.to_string(),
            }
        })?;
        let frame_type = reply.get("type").and_then(Value::as_str).unwrap_or("");
        if frame_type != "hello" {
            let _ = child.kill();
            let _ = child.wait();
            return Err(LogicError::Handshake {
                extension: id,
                message: format!("expected hello, got `{}`", frame_type),
            });
        }
        self.guests.push(ChildGuest {
            id: id.clone(),
            child,
            stdin,
            stdout,
            alive: true,
        });
        Ok(id)
    }

    pub fn extensions(&self) -> Vec<PackId> {
        self.guests.iter().map(|guest| guest.id.clone()).collect()
    }

    /// Runs one tick across every live child extension. A child that fails is
    /// recorded in `errors`, marked dead and killed; the remaining children
    /// still run.
    pub fn tick(&mut self, tick: u64, snapshot: &[u8]) -> TickReport {
        let mut commands = Vec::new();
        let mut errors = Vec::new();
        let mut runs = Vec::new();
        let snapshot_hex = encode_hex(snapshot);
        for guest in &mut self.guests {
            if !guest.alive {
                continue;
            }
            let request = self.next_request;
            self.next_request = self.next_request.wrapping_add(1);
            let call = json!({
                "type": "call",
                "id": request,
                "method": "tick",
                "args": { "tick": tick, "snapshot": snapshot_hex },
            });
            if let Err(error) = write_frame(&mut guest.stdin, &call) {
                errors.push(LogicError::Io {
                    extension: guest.id.clone(),
                    message: error.to_string(),
                });
                guest.alive = false;
                let _ = guest.child.kill();
                continue;
            }
            let reply = match read_frame(&mut guest.stdout) {
                Ok(reply) => reply,
                Err(error) => {
                    errors.push(LogicError::Io {
                        extension: guest.id.clone(),
                        message: error.to_string(),
                    });
                    guest.alive = false;
                    let _ = guest.child.kill();
                    continue;
                }
            };
            if reply.get("type").and_then(Value::as_str) != Some("result")
                || reply.get("id").and_then(Value::as_u64) != Some(request)
            {
                errors.push(LogicError::Protocol {
                    extension: guest.id.clone(),
                    message: "expected result frame for the tick call".to_string(),
                });
                continue;
            }
            let Some(result) = reply.get("result") else {
                errors.push(LogicError::Protocol {
                    extension: guest.id.clone(),
                    message: "result frame has no result object".to_string(),
                });
                continue;
            };
            if result.get("ok").and_then(Value::as_bool) == Some(false) {
                errors.push(LogicError::Protocol {
                    extension: guest.id.clone(),
                    message: result
                        .get("err")
                        .and_then(Value::as_str)
                        .unwrap_or("guest reported failure")
                        .to_string(),
                });
                continue;
            }
            let Some(entries) = result.get("commands").and_then(Value::as_array) else {
                errors.push(LogicError::Protocol {
                    extension: guest.id.clone(),
                    message: "result has no commands array".to_string(),
                });
                continue;
            };
            for entry in entries {
                let Some(text) = entry.as_str() else {
                    errors.push(LogicError::MalformedCommand {
                        extension: guest.id.clone(),
                        message: "command entry is not a hex string".to_string(),
                    });
                    continue;
                };
                let Some(bytes) = decode_hex(text) else {
                    errors.push(LogicError::MalformedCommand {
                        extension: guest.id.clone(),
                        message: "command entry is not valid hex".to_string(),
                    });
                    continue;
                };
                match decode_envelope(&bytes) {
                    Ok(envelope) => commands.push(envelope),
                    Err(error) => errors.push(LogicError::MalformedCommand {
                        extension: guest.id.clone(),
                        message: error.to_string(),
                    }),
                }
            }
            runs.push(RunStat {
                extension: guest.id.clone(),
                snapshot_reads: 1,
                emit_calls: 1,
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

fn write_frame(writer: &mut BufWriter<ChildStdin>, frame: &Value) -> std::io::Result<()> {
    let line = serde_json::to_string(frame).map_err(std::io::Error::other)?;
    writer.write_all(line.as_bytes())?;
    writer.write_all(b"\n")?;
    writer.flush()
}

fn read_frame(reader: &mut BufReader<ChildStdout>) -> std::io::Result<Value> {
    let mut line = String::new();
    let read = reader.read_line(&mut line)?;
    if read == 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "child closed stdout",
        ));
    }
    serde_json::from_str(&line).map_err(std::io::Error::other)
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let hi = hex_digit(bytes[index])?;
        let lo = hex_digit(bytes[index + 1])?;
        out.push((hi << 4) | lo);
        index += 2;
    }
    Some(out)
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Encodes one envelope as the hex payload a child guest returns.
pub fn envelope_hex(envelope: &Envelope) -> String {
    encode_hex(&ludifex_world::encode_envelope(envelope))
}
