# ADRs

One ruling per document. Format: Context, Decision, Why not, Consequences. Every document has an English primary file and a `.zh-CN.md` Chinese twin; the design discussion stays in the wiki.

| # | Subject | Status |
|---|---|---|
| [0001](0001-engine-layers-and-the-extension-boundary.md) | Engine layers and the extension boundary | Accepted 2026-12-16 |
| [0002](0002-reference-driven-incremental-modeling.md) | Reference-driven incremental modeling | Accepted 2026-12-16 |
| [0003](0003-operator-forest-and-four-roots.md) | Operator forest, item trees, and four root origins | Accepted 2026-12-16 |
| [0004](0004-evaluation-cache-retention.md) | Evaluation, cache, invalidation, and retention | Accepted 2026-12-16 |
| [0005](0005-kernel-op-set-and-backend-seam.md) | Kernel op set and the geometry backend seam | Accepted 2026-12-16 (amended 2026-12-28) |
| [0006](0006-module-extension-architecture-on-bevy.md) | Module extension architecture on Bevy | Accepted 2026-12-19 (amended 2026-12-21) |
| [0018](0018-wooden-mannequin-glb.md) | Wooden mannequin characters from a CC0 rigged glTF asset | Accepted 2026-12-29 |
| [0019](0019-procedural-humanoid.md) | Algorithm-generated symmetric low-poly humanoid characters | Accepted 2026-12-29 |
| [0020](0020-procedural-wooden-mannequin.md) | Algorithm-generated wooden mannequin and model source findings | Accepted 2026-12-29 |
| [0021](0021-creature-spec-generator.md) | Data-driven creature spec generator for mannequins and animals | Accepted 2026-12-29 |
| [0022](0022-humanoid-spec-budget.md) | Humanoid on the creature spec generator with triangle budget | Accepted 2026-12-29 |
| [0023](0023-parametric-generator-modeling.md) | Parametric generator modeling and staged structured input | Accepted 2026-12-30 |
| [0024](0024-operation-modes.md) | Modal operation modes and virtual-keyboard HUD | Accepted 2026-12-30 |
| [0025](0025-asset-management-mode.md) | Asset management main mode (god-only) and amiibo drop cursor | Accepted 2026-12-31 |
| [0026](0026-canopy-platforms.md) | Tree canopy as interactive plank platforms | Accepted 2026-12-31 |
| [0027](0027-tree-design.md) | Tree design: canopy layers, leaf layers and tier floors | Accepted 2026-12-31 |
| [0028](0028-dynamic-build-kinds.md) | Dynamic build kinds: trait + registry with stage-typed plans | Accepted 2026-12-31 |
| [0029](0029-tall-grass-and-tree-felling.md) | Tall hiding grass and tree felling destruction | Accepted 2026-12-31 |
| [0030](0030-melee-lock.md) | Melee lock and qi track duel | Accepted 2026-12-31 (landed 2027-01-01; field-of-view basis revised 2027-01-02) |
| [0031](0031-tree-defense-modes.md) | Tree defense modes: omni-directional default and directional defensive trees | Accepted 2026-12-31 (landed 2027-01-01) |
| [0032](0032-action-system.md) | Action system: state-derived flying kick, wheel steering and leg clash | Accepted 2027-01-01 (first slice landed) |
| [0033](0033-arena-scene-and-streaming.md) | Debug arena, async layered streaming, user buildings, 2km hex map, LOD refresh, fog/sniper, scene storage | Accepted 2027-01-01 (streaming/map/buildings landed; infinite map and journal/voxel persistence pending) |
| [0034](0034-teleport-markers-and-staged-data.md) | Teleport markers, character model tiers and staged building user data | Accepted 2027-01-01 (character tiers, marker/array teleport, staged plans, god airdrop landed) |
| [0035](0035-combat-teleport-momentum-and-beacon.md) | Combat teleport: momentum-preserving beacon teleport and presentation | Accepted 2027-01-01 (design ruling; implementation pending) |
| [0036](0036-combat-attributes-qi-and-element-magic.md) | Combat attributes, qi and element magic | Accepted 2027-01-02 (design ruling; implementation pending) |
| [0037](0037-canopy-cushion-and-rebound.md) | Canopy cushion and rebound | Accepted 2027-01-02 (design ruling; implementation pending) |
| [0038](0038-arpg-moba-modes-aiming-and-teleport.md) | ARPG/MOBA play modes, per-spell aiming interaction and combat teleport | Accepted 2027-01-02 (modes/camera/click-move/build landed; aiming modes and combat teleport pending) |
| [0039](0039-gameplay-stream-processing.md) | Gameplay stream processing: keyed events, operators and tick windows | Accepted 2027-01-02 (design ruling; landed: runtime core, input/pointer normalization, wheel, combat-action pilot, vocabulary + StreamBridge, locomotion operator) |
| [0040](0040-mode-state-machine-and-input-classification.md) | Unified mode state machine and modes as input classification (Duet pattern) | Accepted 2027-01-03 (landed) |
| [0041](0041-teleport-modes-spatial-potential-and-combat-tempo.md) | Teleport targeting modes, spatial potential and combat tempo (beacon retired) | Accepted 2027-01-03 (design ruling; implementation pending) |
| [0042](0042-combat-hit-detection-source-observations-and-stream-judgement.md) | Combat hit detection: ECS sensors observe contacts, stream operators judge hits | Accepted 2027-01-03 (design ruling; implementation pending) |
| [0017](0017-terrain-visibility.md) | Terrain visibility and triangle tiling: full-map visibility, paired diagonals, fog range | Accepted 2026-12-29 |
| [0016](0016-terrain-normals-and-lowpoly-models.md) | Terrain winding fix and procedural low-poly models | Accepted 2026-12-29 |
| [0015](0015-viewport-frame.md) | Movable, scalable, rotatable render-to-texture viewport frame | Accepted 2026-12-29 |
| [0014](0014-zoom-free-viewport-and-hud-polish.md) | Wheel zoom, free-viewport manipulation and compact crosshair HUD | Accepted 2026-12-29 |
| [0013](0013-lock-hotkeys-and-hud.md) | Unified F lock hotkeys, god/game rules and lock HUD | Accepted 2026-12-29 |
| [0012](0012-rts-click-and-box-selection.md) | RTS mouse click selection and box selection | Accepted 2026-12-29 |
| [0011](0011-protagonist-and-camera-locks.md) | Protagonist model, RPG/RTS control modes and camera locks | Accepted 2026-12-29 |
| [0010](0010-console-help-and-child-extensions.md) | Command console, help overlay and induction-shaped child logic extensions | Accepted 2026-12-29 |
| [0009](0009-mesh-terrain-sculpt-and-roaming-camera.md) | Mesh heightfield terrain, object-scoped tools and roaming camera | Accepted 2026-12-28 (amended 2026-12-30) |
| [0008](0008-terrain-chunk-names.md) | Terrain chunk names | Accepted 2026-12-28 |
| [0007](0007-performance-route-chunks-and-procedural-geometry.md) | Performance route for chunks and procedural geometry | Accepted 2026-12-28 (Phase 10 landed) |
