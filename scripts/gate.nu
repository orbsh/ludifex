#!/usr/bin/env nu
# The workspace gate: tests, then clippy with warnings denied.
$env.NO_PROXY = "*"

print $"-- gate 1: workspace tests"
^cargo test --workspace
if $env.LAST_EXIT_CODE != 0 {
    error make {msg: "the workspace test gate failed"}
}

print $"-- gate 2: clippy"
^cargo clippy --workspace --all-targets -- -D warnings
if $env.LAST_EXIT_CODE != 0 {
    error make {msg: "the clippy gate failed"}
}

print "all gates passed"
