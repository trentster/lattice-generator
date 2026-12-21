//! Writes one mesh as a glTF document and as many `.bin` pieces as it takes to keep each under
//! the size of one plugin file write. Same material throughout, so it opens as one body.
use crate::mesher::Mesh;
use std::fmt::Write;

pub const PIECE: usize = 1024 * 1024;

pub struct Files { pub json: String, pub pieces: Vec<(String, Vec<u8>)> }

/// Coordinates are written in metres with Z up (insert with `up: "z"`).
pub fn write(mesh: &Mesh, name: &str) -> Files {
    let mut slot = vec![u32::MAX; mesh.points.len()];
    let mut pieces = Vec::new();
    let (mut buffers, mut views, mut accessors, mut prims) = (String::new(), String::new(), String::new(), String::new());
    let mut start = 0;
    while start < mesh.tris.len() {
        let (mut pos, mut idx): (Vec<[f32; 3]>, Vec<u32>) = (Vec::new(), Vec::new());
        let mut used = Vec::new();
        let mut end = start;
        while end < mesh.tris.len() && (pos.len() + 3) * 12 + (idx.len() + 3) * 4 <= PIECE {
            for v in mesh.tris[end] {
                if slot[v as usize] == u32::MAX {
                    slot[v as usize] = pos.len() as u32;
                    used.push(v);
                    pos.push(mesh.points[v as usize].map(|c| (c / 1000.0) as f32));
                }
                idx.push(slot[v as usize]);
            }
            end += 1;
        }
        for v in used { slot[v as usize] = u32::MAX }
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in &pos { for k in 0..3 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]) } }
        let mut bin = Vec::with_capacity(pos.len() * 12 + idx.len() * 4);
        for c in pos.iter().flatten() { bin.extend(c.to_le_bytes()) }
        let split = bin.len();
        for i in &idx { bin.extend(i.to_le_bytes()) }
        let k = pieces.len();
        let comma = if k > 0 { "," } else { "" };
        let file = format!("{name}-{k:03}.bin");
        let _ = write!(buffers, r#"{comma}{{"uri":"{file}","byteLength":{}}}"#, bin.len());
        let _ = write!(views, r#"{comma}{{"buffer":{k},"byteOffset":0,"byteLength":{split}}},{{"buffer":{k},"byteOffset":{split},"byteLength":{}}}"#, bin.len() - split);
        let _ = write!(accessors, r#"{comma}{{"bufferView":{},"componentType":5126,"count":{},"type":"VEC3","min":{lo:?},"max":{hi:?}}},{{"bufferView":{},"componentType":5125,"count":{},"type":"SCALAR"}}"#, 2 * k, pos.len(), 2 * k + 1, idx.len());
        let _ = write!(prims, r#"{comma}{{"attributes":{{"POSITION":{}}},"indices":{}}}"#, 2 * k, 2 * k + 1);
        pieces.push((file, bin));
        start = end;
    }
    let json = format!(r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],"meshes":[{{"name":"Lattice","primitives":[{prims}]}}],"buffers":[{buffers}],"bufferViews":[{views}],"accessors":[{accessors}]}}"#);
    Files { json, pieces }
}
