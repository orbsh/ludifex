# PLAN

[中文版](PLAN.zh-CN.md)

Status: pre-alpha. Landed through Phase 35 (phases 0–35 are in git history; rulings live in [adr/](adr/README.md), design discussion in the wiki `game-design-logic.md`). This file is the work order: one-line summaries grouped by theme. Details and decisions live in the linked ADRs; the gate is `scripts/gate.nu`.

## 1. Gameplay / Camera (high priority)

- **Play modes and cameras** (ADR-0038, landed): `MainMode = Arpg | Moba | God | Assets`. ARPG merges the old FPS/RPG (third-person behind-above head, 4.5 m behind and 0.55 m above the head at level view; a ranged weapon pulls the camera forward to a first-person-like framing; looking up clamps the camera to terrain + 0.35 m). MOBA is 45° top-down with a manual viewport lock (`V`, `mode lock on|off`, `mode rts` = unlocked). Tab switches ARPG <-> MOBA, Esc returns to the default mode. Wheel is the leg action input in ARPG (ADR-0032), camera height in MOBA only.
- **Click-to-move** (ADR-0038, landed): MOBA locked walks the protagonist to the clicked target/ground; MOBA unlocked selects, box-selects and orders the selection to walk. A walk order survives the MOBA -> ARPG switch; direct input cancels it. No pathfinding yet: straight-line walk with local obstacle sliding, obstacles can block it (open).
- **Spell aiming grammar by mode** (ADR-0038, pending): ARPG aims along the camera/character line (crosshair with pitch: projectile and facing-direction ground wave; no free cursor so no area targeting); MOBA aims with the cursor on the ground plane (directional wave from cursor start/direction, designated area, ground-plane projectile). Castable = mode supports the aiming kind and rules enable the spell.
- **Combat teleport as a skill** (ADR-0038, pending; ADR-0035 beacon, ADR-0034 arrays): normal combat skill in MOBA with range = the visible area and a time limit; in unlocked MOBA switching the view to set a teleport point costs more time and mana by distance; fixed teleport arrays are constructed buildings with more restrictions; god-mode markers/arrays are editor-only. Teleport is magic's counter to melee and its strength is asymmetric per mode's information field: a teleport behind the player is hard to notice in ARPG but has little effect in top-down MOBA.
- **Weapon-type camera coupling** (ADR-0038): ranged weapons drive the forward camera; currently approximated by the `fps` auxiliary style until the weapon system exists.
- **Pathfinding for click-move** (open): A*/navmesh or grid search for the protagonist and `CharacterMoveOrders`; today movement is straight-line plus obstacle resolve.

## 2. Actions (spells, melee)

- **Element magic** (ADR-0036, pending): combat attributes, qi, four elements, mixed spells and per-spell element recipes, per-element slots capped by field element activity, affinity and proficiency; no class table. Aiming kinds come from ADR-0038.
- **Melee / combat actions** (ADR-0032, partially landed): state-derived flying kick, wheel steering and spin kick, leg clash; ADR-0030 melee lock and qi duel; ADR-0035 combat teleport momentum/beacon/arrival timeline; ADR-0037 canopy cushion and rebound.
- **Locomotion** (landed): walk/run/jump/dash/side-step/slide/crawl/climb, double-tap and buffer timers; `PlayerInput.wheel_steps` feeds the leg action. Wheel no longer zooms ARPG.

## 3. UI

- **Landed**: virtual-keyboard HUD per mode/build stage (ADR-0024, revised by ADR-0038), help overlay + config tabs + command console (ADR-0010), god-only asset management panel (ADR-0025), build wireframe/plan UI (ADR-0028), old top-centre lock HUD removed and full-window viewport frame (ADR-0038).
- **Open**: spell aiming UI for the mode grammar (ARPG crosshair aim, MOBA ground direction line / area ring preview); UI unification and Chinese/English wording sync for the ARPG/MOBA modes; camera tab and help text reflect the final mode/aiming rules.

## 4. Other open items

- B-rep kernels are deferred until exact curved surfaces or CAD import become a requirement (ADR-0005); 9f uses the mesh backend.
- Reference naming: anchor names are stable ids across republish (ADR-0008); terrain chunks are named `terrain/<x>/<z>`.
- Resident child logic extensions: per-tick timeout/epoch budget and replacing the hand-written JSON-line subset with the async `induction-host` crate (Phase 18.4 pending).
- Performance: GPU frame timings and draw-call counters are still unmeasured (ADR-0007 numbers table is headless-only).
- Character assets: 27k mannequin removed; the 1k comparison tier stays in camp (ADR-0034).
