# Project overlay for ludifex (loaded automatically when PWD contains x.nu).
const ROOT = path self .
const MANIFEST = $ROOT | path join Cargo.toml

# Run the window app in the debug profile (incremental-friendly).
export def app [seed: int = 2026] {
    ^cargo run --offline --manifest-path $MANIFEST -p ludifex-app -- $seed
}

# Run the window app in the release profile (slow first build, then cached).
export def app-release [seed: int = 2026] {
    ^cargo run --offline --manifest-path $MANIFEST --release -p ludifex-app -- $seed
}

# Type-check the workspace and all targets; extra cargo flags are appended.
export def check [...extra: string] {
    ^cargo check --offline --manifest-path $MANIFEST --workspace --all-targets ...$extra
}

# Build one package in the debug profile (default: the window app).
export def build [pkg: string = "ludifex-app"] {
    ^cargo build --offline --manifest-path $MANIFEST -p $pkg
}

# Run tests for one package, or the whole workspace when pkg is empty.
export def test [pkg: string = "", ...extra: string] {
    if ($pkg | is-empty) {
        ^cargo test --offline --manifest-path $MANIFEST ...$extra
    } else {
        ^cargo test --offline --manifest-path $MANIFEST -p $pkg ...$extra
    }
}

# Run the workspace gate: tests, mesh-backend tests, clippy with warnings denied.
export def gate [] {
    ^nu ($ROOT | path join scripts/gate.nu)
}

# Clean old crate versions from the shared cargo cache (dry-run unless --apply).
export def gc [...extra: string] {
    ^cargo gc ...$extra
}
