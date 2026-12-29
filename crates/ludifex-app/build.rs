//! On NixOS the X11/Wayland/Vulkan client libraries live in per-package store
//! paths that are not in the dynamic loader search path; winit and wgpu
//! dlopen them by soname, so add the directories as RUNPATH entries. Other
//! distributions find the libraries through their normal loader cache and the
//! extra entries are harmless.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn store_lib(prefix: &str, lib: &str) -> Option<PathBuf> {
    let store = Path::new("/nix/store");
    if !store.is_dir() {
        return None;
    }
    let mut candidates: Vec<(String, PathBuf)> = Vec::new();
    let entries = fs::read_dir(store).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !name.contains(prefix) || name.ends_with(".drv") {
            continue;
        }
        let lib_dir = entry.path().join("lib");
        if lib_dir.join(lib).exists() {
            candidates.push((name.to_string(), lib_dir));
        }
    }
    candidates.sort_by(|a, b| a.0.cmp(&b.0));
    candidates.pop().map(|(_, dir)| dir)
}

fn main() {
    println!("cargo:rerun-if-env-changed=WAYLAND_LIB_DIR");
    println!("cargo:rerun-if-env-changed=X11_LIB_DIR");
    println!("cargo:rerun-if-env-changed=XKBCOMMON_LIB_DIR");
    println!("cargo:rerun-if-env-changed=VULKAN_LIB_DIR");
    let mut dirs: Vec<PathBuf> = Vec::new();
    for (env_key, prefix, lib) in [
        ("WAYLAND_LIB_DIR", "-wayland-", "libwayland-client.so.0"),
        ("X11_LIB_DIR", "-libx11-", "libX11.so.6"),
        ("XKBCOMMON_LIB_DIR", "-libxkbcommon-", "libxkbcommon.so.0"),
        ("VULKAN_LIB_DIR", "-vulkan-loader-", "libvulkan.so.1"),
    ] {
        if let Ok(dir) = env::var(env_key) {
            dirs.push(PathBuf::from(dir));
        } else if let Some(dir) = store_lib(prefix, lib) {
            dirs.push(dir);
        }
    }
    let driver_dir = PathBuf::from("/run/opengl-driver/lib");
    if driver_dir.is_dir() {
        dirs.push(driver_dir);
    }
    dirs.sort();
    dirs.dedup();
    for dir in dirs {
        if let Some(path) = dir.to_str() {
            println!("cargo:rustc-link-arg=-Wl,-rpath,{path}");
        }
    }
}
