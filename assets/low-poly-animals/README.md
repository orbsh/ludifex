# Grab3D Low Poly animals (CC0)

- Source: Grab3D `models/animals/low-poly-*` (26 models), CC0 1.0 Universal, static GLB, palette textures, 1 node / 1 material, no rig.
- Files: `low-poly-*.glb`, ~200–600 KB each; triangle counts 1,990–5,994 (`low-poly-crab` 5,994; octopus 3,999; most land animals ~2,996–3,000; birds/fish ~1,990–2,500).
- Original authored real-world dimensions vary from 0.09 m (bird) to 14.14 m (humpback whale); the scene displays them in a ring outside the fence with per-model scale normalized to max dimension 1.7 m (`animals.rs::LOW_POLY_ANIMALS`).
- Used by: `crates/ludifex-app/src/main.rs` showcase spawn loop with nameplates (`<Name> <tri count>`).
