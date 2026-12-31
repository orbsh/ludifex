//! Third-person line-of-sight fading: trees between the camera and the
//! protagonist swap to shared translucent materials so the hero stays visible.

use bevy::prelude::*;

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

pub(crate) struct LudifexOcclusionPlugin;

impl Plugin for LudifexOcclusionPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            (fade_canopies, fade_trunks).after(TransformSystems::Propagate),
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
        let swaps = [
            (
                visual.outline_child,
                &materials.outline,
                &materials.faded_outline,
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
        &Transform,
        &TrunkOccluder,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let segment = view_segment(&cameras, &anchor);
    for (transform, occluder, mut material) in &mut trunks {
        let occluded = segment.is_some_and(|(from, to)| {
            let center =
                transform.translation + transform.rotation * (occluder.center * transform.scale);
            let half = occluder.half * transform.scale;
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
