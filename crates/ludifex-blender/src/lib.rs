//! Blender bridge: glTF import with anchors and publish migration.
//!
//! A node carrying `extras.ludifex.anchors` (an array of `{ name, translation?,
//! rotation? }`) contributes anchors to the imported tree; a node carrying
//! `extras.ludifex.role = "anchor"` is itself a socket named by the node name,
//! with the node's transform. Importing a glTF document creates an
//! `Import`-origin author item tree; republishing into the same tree replaces
//! its anchors through the command bus and migrates instance nodes by anchor
//! name, dropping those whose anchor disappeared with a degradation record.

use std::collections::BTreeSet;

use gltf::Gltf;
use ludifex_world::{
    Anchor, Command, CommandOutcome, PublishReport, TreeId, TreeKind, TreeMode, World, WorldError,
    apply,
};
use thiserror::Error;

/// Why a glTF import or republish failed.
#[derive(Debug, Error)]
pub enum ImportError {
    #[error("invalid glTF: {0}")]
    Gltf(#[from] gltf::Error),
    #[error("invalid ludifex extras on node {node:?}: {message}")]
    Extras {
        node: Option<String>,
        message: String,
    },
    #[error(transparent)]
    World(#[from] WorldError),
}

/// Imports a glTF document into a new `Import`-origin author item tree and
/// returns that tree's id.
pub fn import_gltf(world: &mut World, gltf_bytes: &[u8]) -> Result<TreeId, ImportError> {
    let anchors = parse_anchors(gltf_bytes)?;
    let tree = world.create_tree(TreeKind::Item, TreeMode::Author);
    match apply(world, Command::PublishAnchors { tree, anchors })? {
        CommandOutcome::Published(_) => Ok(tree),
        other => unreachable!("PublishAnchors yields Published, got {other:?}"),
    }
}

/// Republishes a new glTF version into an existing tree: reuses the tree,
/// replaces its anchors and migrates standing instances by anchor name.
pub fn republish_gltf(
    world: &mut World,
    tree: TreeId,
    gltf_bytes: &[u8],
) -> Result<PublishReport, ImportError> {
    let anchors = parse_anchors(gltf_bytes)?;
    match apply(world, Command::PublishAnchors { tree, anchors })? {
        CommandOutcome::Published(report) => Ok(report),
        other => unreachable!("PublishAnchors yields Published, got {other:?}"),
    }
}

fn parse_anchors(gltf_bytes: &[u8]) -> Result<Vec<Anchor>, ImportError> {
    let gltf = Gltf::from_slice(gltf_bytes)?;
    let mut anchors = Vec::new();
    let mut seen = BTreeSet::new();
    for node in gltf.nodes() {
        let Some(raw) = node.extras().as_ref() else {
            continue;
        };
        let node_name = node.name().map(str::to_string);
        let value: serde_json::Value =
            serde_json::from_str(raw.get()).map_err(|error| ImportError::Extras {
                node: node_name.clone(),
                message: error.to_string(),
            })?;
        let Some(ludifex) = value.get("ludifex") else {
            continue;
        };

        if ludifex.get("role").and_then(|role| role.as_str()) == Some("anchor") {
            let name = node_name.clone().ok_or_else(|| ImportError::Extras {
                node: None,
                message: "an anchor-role node needs a name".to_string(),
            })?;
            let (translation, rotation, _scale) = node.transform().decomposed();
            push_anchor(
                &mut anchors,
                &mut seen,
                Anchor::with_rotation(name, f32s3(translation), f32s4(rotation)),
            )?;
        }

        if let Some(entries) = ludifex.get("anchors").and_then(|list| list.as_array()) {
            for entry in entries {
                let name = entry
                    .get("name")
                    .and_then(|name| name.as_str())
                    .ok_or_else(|| ImportError::Extras {
                        node: node_name.clone(),
                        message: "an anchor entry needs a name".to_string(),
                    })?;
                let translation = numbers::<3>(
                    entry.get("translation"),
                    node_name.as_deref(),
                    "translation",
                )?
                .unwrap_or([0.0, 0.0, 0.0]);
                let rotation =
                    numbers::<4>(entry.get("rotation"), node_name.as_deref(), "rotation")?
                        .unwrap_or([0.0, 0.0, 0.0, 1.0]);
                push_anchor(
                    &mut anchors,
                    &mut seen,
                    Anchor::with_rotation(name.to_string(), translation, rotation),
                )?;
            }
        }
    }
    Ok(anchors)
}

fn push_anchor(
    anchors: &mut Vec<Anchor>,
    seen: &mut BTreeSet<String>,
    anchor: Anchor,
) -> Result<(), ImportError> {
    if !seen.insert(anchor.name.clone()) {
        return Err(ImportError::Extras {
            node: None,
            message: format!("duplicate anchor name {:?}", anchor.name),
        });
    }
    anchors.push(anchor);
    Ok(())
}

fn f32s3(values: [f32; 3]) -> [f64; 3] {
    [
        f64::from(values[0]),
        f64::from(values[1]),
        f64::from(values[2]),
    ]
}

fn f32s4(values: [f32; 4]) -> [f64; 4] {
    [
        f64::from(values[0]),
        f64::from(values[1]),
        f64::from(values[2]),
        f64::from(values[3]),
    ]
}

fn numbers<const N: usize>(
    value: Option<&serde_json::Value>,
    node: Option<&str>,
    field: &str,
) -> Result<Option<[f64; N]>, ImportError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let items = value.as_array().ok_or_else(|| ImportError::Extras {
        node: node.map(str::to_string),
        message: format!("{field} is not an array"),
    })?;
    if items.len() != N {
        return Err(ImportError::Extras {
            node: node.map(str::to_string),
            message: format!("{field} needs {N} numbers, got {}", items.len()),
        });
    }
    let mut out = [0.0; N];
    for (index, item) in items.iter().enumerate() {
        out[index] = item.as_f64().ok_or_else(|| ImportError::Extras {
            node: node.map(str::to_string),
            message: format!("{field}[{index}] is not a number"),
        })?;
    }
    Ok(Some(out))
}
