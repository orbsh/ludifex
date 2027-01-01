//! Third-person line-of-sight fading: trees between the camera and the
//! protagonist swap to shared translucent materials so the hero stays visible.

use std::collections::HashMap;

use bevy::material::AlphaMode;
use bevy::prelude::*;
use ludifex_bevy::LudifexObstacles;
use ludifex_world::VegetationKind;

use crate::canopy::{CanopyMaterials, CanopySeason, CanopyVisual};
use crate::{FollowCamera, ProtagonistAnchor};

/// Local-space AABB of a tree canopy, stored on its root entity.
#[derive(Component, Debug, Clone, Copy)]
pub(crate) struct OccluderBounds {
    pub center: Vec3,
    pub half: Vec3,
}

/// Unit-scale trunk occluder with its opaque and translucent material handles.
#[derive(Component, Debug, Clone)]
pub(crate) struct TrunkOccluder {
    pub center: Vec3,
    pub half: Vec3,
    pub normal: Handle<StandardMaterial>,
    pub faded: Handle<StandardMaterial>,
}

/// Single-mesh building occluder with its opaque and translucent materials.
#[derive(Component, Debug, Clone)]
pub(crate) struct BuiltOccluder {
    pub normal: Handle<StandardMaterial>,
    pub faded: Handle<StandardMaterial>,
}

/// A non-protagonist character/animal group whose descendant meshes fade when
/// the group blocks the camera-to-protagonist sight line.
#[derive(Component, Debug)]
pub(crate) struct FadeGroup {
    /// Local-space centre relative to the actor root.
    pub center: Vec3,
    /// Local-space half extents (already scaled to world size).
    pub half: Vec3,
    pub faded: bool,
    pub originals: Vec<(Entity, Handle<StandardMaterial>)>,
}

#[derive(Resource, Default)]
pub(crate) struct FadeMaterialCache {
    map: HashMap<Handle<StandardMaterial>, Handle<StandardMaterial>>,
}

pub(crate) struct LudifexOcclusionPlugin;

impl Plugin for LudifexOcclusionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FadeMaterialCache>().add_systems(
            PostUpdate,
            (fade_canopies, fade_trunks, fade_groups, fade_buildings)
                .after(TransformSystems::Propagate),
        );
    }
}

fn view_segment(
    cameras: &Query<&GlobalTransform, With<FollowCamera>>,
    anchor: &ProtagonistAnchor,
) -> Option<(Vec3, Vec3)> {
    let camera = cameras.iter().next()?.translation();
    let target = anchor.0 + Vec3::new(0.0, 1.1, 0.0);
    if camera.distance(target) < 0.6 {
        return None;
    }
    Some((camera, target))
}

fn segment_hits_aabb(from: Vec3, to: Vec3, center: Vec3, half: Vec3) -> bool {
    if half.min_element() <= 0.0 {
        return false;
    }
    let direction = to - from;
    let min = center - half;
    let max = center + half;
    let mut t_min = 0.0f32;
    let mut t_max = 1.0f32;
    for axis in 0..3 {
        let origin = from[axis];
        let dir = direction[axis];
        if dir.abs() < 1e-6 {
            if origin < min[axis] || origin > max[axis] {
                return false;
            }
        } else {
            let inv = 1.0 / dir;
            let mut t1 = (min[axis] - origin) * inv;
            let mut t2 = (max[axis] - origin) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            t_min = t_min.max(t1);
            t_max = t_max.min(t2);
            if t_min > t_max {
                return false;
            }
        }
    }
    t_max > 0.03 && t_min < 0.97
}

#[allow(clippy::type_complexity)]
fn fade_canopies(
    cameras: Query<&GlobalTransform, With<FollowCamera>>,
    anchor: Res<ProtagonistAnchor>,
    season: Res<CanopySeason>,
    materials: Res<CanopyMaterials>,
    visuals: Query<(&CanopyVisual, &GlobalTransform, &OccluderBounds)>,
    mut mesh_materials: Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    let segment = view_segment(&cameras, &anchor);
    for (visual, transform, bounds) in &visuals {
        let occluded = segment.is_some_and(|(from, to)| {
            let center = transform.translation() + bounds.center;
            let half = bounds.half * transform.scale();
            segment_hits_aabb(from, to, center, half)
        });
        let kind = visual.layout.kind;
        let normal_lit = materials
            .lit
            .get(&(*season, kind))
            .unwrap_or(&materials.outline);
        let normal_shadow = materials
            .shadow
            .get(&(*season, kind))
            .unwrap_or(&materials.outline);
        let faded_lit = materials
            .faded_lit
            .get(&(*season, kind))
            .unwrap_or(&materials.faded_outline);
        let faded_shadow = materials
            .faded_shadow
            .get(&(*season, kind))
            .unwrap_or(&materials.faded_outline);
        // Winter leafless trees use the transparent-phase winter outline; do
        // not let the per-frame fade restore the opaque outline material over
        // it (the opaque hull paints leaf panels black/grey in winter).
        let outline_normal = if *season == CanopySeason::Winter && kind != VegetationKind::Conifer {
            &materials.outline_winter
        } else {
            &materials.outline
        };
        let swaps = [
            (
                visual.outline_child,
                outline_normal,
                &materials.faded_outline,
            ),
            (
                visual.contour_child,
                &materials.contour,
                &materials.faded_edges,
            ),
            (
                visual.contour_floor_child,
                &materials.contour,
                &materials.faded_edges,
            ),
            (visual.shadow_child, normal_shadow, faded_shadow),
            (visual.lit_child, normal_lit, faded_lit),
            (visual.edges_child, &materials.edges, &materials.faded_edges),
        ];
        for (entity, normal, faded) in swaps {
            let want = if occluded { faded } else { normal };
            if let Ok(mut material) = mesh_materials.get_mut(entity)
                && material.0 != *want
            {
                material.0 = want.clone();
            }
        }
    }
}

fn fade_trunks(
    cameras: Query<&GlobalTransform, With<FollowCamera>>,
    anchor: Res<ProtagonistAnchor>,
    mut trunks: Query<(
        &GlobalTransform,
        &TrunkOccluder,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let segment = view_segment(&cameras, &anchor);
    for (transform, occluder, mut material) in &mut trunks {
        let occluded = segment.is_some_and(|(from, to)| {
            let scale = transform.scale();
            let center = transform.translation() + transform.rotation() * (occluder.center * scale);
            let half = occluder.half * scale;
            segment_hits_aabb(from, to, center, half)
        });
        let want = if occluded {
            &occluder.faded
        } else {
            &occluder.normal
        };
        if material.0 != *want {
            material.0 = want.clone();
        }
    }
}

fn faded_material(
    source: &Handle<StandardMaterial>,
    cache: &mut FadeMaterialCache,
    materials: &mut Assets<StandardMaterial>,
) -> Handle<StandardMaterial> {
    if let Some(handle) = cache.map.get(source) {
        return handle.clone();
    }
    let Some(material) = materials.get(source).cloned() else {
        return source.clone();
    };
    let color = material.base_color.to_srgba();
    let mut faded = material;
    faded.base_color = Color::srgba(color.red, color.green, color.blue, color.alpha * 0.30);
    faded.alpha_mode = AlphaMode::Blend;
    let handle = materials.add(faded);
    cache.map.insert(source.clone(), handle.clone());
    handle
}

fn collect_descendants(entity: Entity, children: &Query<&Children>, out: &mut Vec<Entity>) {
    if let Ok(kids) = children.get(entity) {
        for child in kids.iter() {
            out.push(child);
            collect_descendants(child, children, out);
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn fade_groups(
    cameras: Query<&GlobalTransform, With<FollowCamera>>,
    anchor: Res<ProtagonistAnchor>,
    mut groups: Query<(Entity, &GlobalTransform, &mut FadeGroup)>,
    children: Query<&Children>,
    mut mesh_materials: Query<&mut MeshMaterial3d<StandardMaterial>>,
    mut cache: ResMut<FadeMaterialCache>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let segment = view_segment(&cameras, &anchor);
    for (root, transform, mut group) in &mut groups {
        let occluded = segment.is_some_and(|(from, to)| {
            let center = transform.translation() + transform.rotation() * group.center;
            let half = group.half * transform.scale();
            segment_hits_aabb(from, to, center, half)
        });
        if occluded == group.faded {
            continue;
        }
        if group.originals.is_empty() {
            let mut descendants = Vec::new();
            collect_descendants(root, &children, &mut descendants);
            for descendant in descendants {
                if let Ok(material) = mesh_materials.get_mut(descendant) {
                    group.originals.push((descendant, material.0.clone()));
                }
            }
        }
        for (entity, original) in &group.originals {
            let Ok(mut material) = mesh_materials.get_mut(*entity) else {
                continue;
            };
            if occluded {
                let faded = faded_material(original, &mut cache, &mut materials);
                if material.0 != faded {
                    material.0 = faded;
                }
            } else if material.0 != *original {
                material.0 = original.clone();
            }
        }
        group.faded = occluded;
    }
}

fn built_occludes(from: Vec3, to: Vec3, obstacles: &LudifexObstacles) -> bool {
    for segment in &obstacles.built_segments {
        let center = Vec3::new(
            (segment.a[0] + segment.b[0]) * 0.5,
            (segment.bottom + segment.top) * 0.5,
            (segment.a[1] + segment.b[1]) * 0.5,
        );
        let half = Vec3::new(
            (segment.a[0] - segment.b[0]).abs() * 0.5 + segment.radius,
            (segment.top - segment.bottom) * 0.5,
            (segment.a[1] - segment.b[1]).abs() * 0.5 + segment.radius,
        );
        if segment_hits_aabb(from, to, center, half) {
            return true;
        }
    }
    for box_collider in &obstacles.built_boxes {
        let (sin, cos) = box_collider.rotation.sin_cos();
        let hx = cos.abs() * box_collider.half[0] + sin.abs() * box_collider.half[1];
        let hz = sin.abs() * box_collider.half[0] + cos.abs() * box_collider.half[1];
        let center = Vec3::new(
            box_collider.center[0],
            (box_collider.bottom + box_collider.top) * 0.5,
            box_collider.center[1],
        );
        let half = Vec3::new(hx, (box_collider.top - box_collider.bottom) * 0.5, hz);
        if segment_hits_aabb(from, to, center, half) {
            return true;
        }
    }
    for cylinder in &obstacles.built_cylinders {
        let center = Vec3::new(
            cylinder.center[0],
            (cylinder.bottom + cylinder.top) * 0.5,
            cylinder.center[1],
        );
        let half = Vec3::new(
            cylinder.radius,
            (cylinder.top - cylinder.bottom) * 0.5,
            cylinder.radius,
        );
        if segment_hits_aabb(from, to, center, half) {
            return true;
        }
    }
    false
}

fn fade_buildings(
    cameras: Query<&GlobalTransform, With<FollowCamera>>,
    anchor: Res<ProtagonistAnchor>,
    obstacles: Res<LudifexObstacles>,
    mut buildings: Query<(&BuiltOccluder, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let segment = view_segment(&cameras, &anchor);
    let occluded = segment.is_some_and(|(from, to)| built_occludes(from, to, &obstacles));
    for (occluder, mut material) in &mut buildings {
        let want = if occluded {
            &occluder.faded
        } else {
            &occluder.normal
        };
        if material.0 != *want {
            material.0 = want.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_hits_box_only_between_camera_and_target() {
        let from = Vec3::new(0.0, 2.0, 0.0);
        let to = Vec3::new(0.0, 2.0, 10.0);
        let hit = Vec3::new(0.0, 2.0, 5.0);
        let behind_camera = Vec3::new(0.0, 2.0, -5.0);
        let off_side = Vec3::new(3.0, 2.0, 5.0);
        let half = Vec3::splat(0.5);
        assert!(segment_hits_aabb(from, to, hit, half));
        assert!(!segment_hits_aabb(from, to, behind_camera, half));
        assert!(!segment_hits_aabb(from, to, off_side, half));
    }
}
