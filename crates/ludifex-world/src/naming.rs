//! Canonical names for terrain chunks (ADR-0008): `terrain/<x>/<z>` with
//! signed 32-bit grid coordinates, stable across republish and world seeds.

use crate::chunk::ChunkId;

pub fn terrain_chunk_name(chunk: ChunkId) -> String {
    let x = (chunk.0 as u32) as i32;
    let z = ((chunk.0 >> 32) as u32) as i32;
    format!("terrain/{x}/{z}")
}

pub fn terrain_chunk_from_name(name: &str) -> Option<ChunkId> {
    let rest = name.strip_prefix("terrain/")?;
    let (x, z) = rest.split_once('/')?;
    if z.contains('/') {
        return None;
    }
    let x: i32 = x.parse().ok()?;
    let z: i32 = z.parse().ok()?;
    let x = (x as u32) as u64;
    let z = (z as u32) as u64;
    Some(ChunkId(x | (z << 32)))
}
