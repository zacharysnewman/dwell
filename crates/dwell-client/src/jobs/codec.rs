//! Jobs and results as bytes, for `postMessage` between the main thread and the workers (one
//! transferable buffer each way). Little-endian; every message starts with the job id (u32).

use dwell_mesh::{ChunkMeshes, FlatMesh, MeshArrays, SectionMeshes};
use dwell_world::ChunkCoord;
use dwell_world::lod::{LodBounds, LodCoord};
use dwell_world::tree_tint::Tint;

use super::{Job, Output};

#[derive(Default)]
struct W(Vec<u8>);

impl W {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    /// A length, then each value's `N` little-endian bytes, written into space made at once
    /// (BUGS.md #72: a push per value, with the buffer doubling under a mesh job's 248 KB sky
    /// volume, was `encode_job`'s 0.13–0.27 s of the main thread in a phone flight).
    fn values<T: Copy, const N: usize>(&mut self, v: &[T], le: impl Fn(T) -> [u8; N]) {
        self.u32(v.len() as u32);
        let start = self.0.len();
        self.0.resize(start + N * v.len(), 0);
        for (d, &x) in self.0[start..].chunks_exact_mut(N).zip(v) {
            d.copy_from_slice(&le(x));
        }
    }
    fn u16s(&mut self, v: &[u16]) {
        self.values(v, u16::to_le_bytes);
    }
    fn u32s(&mut self, v: &[u32]) {
        self.values(v, u32::to_le_bytes);
    }
    fn f32s(&mut self, v: &[f32]) {
        self.values(v, f32::to_le_bytes);
    }
    fn bytes(&mut self, v: &[u8]) {
        self.u32(v.len() as u32);
        self.0.extend_from_slice(v);
    }
    fn opt_f32s(&mut self, v: &Option<Vec<f32>>) {
        match v {
            Some(v) => {
                self.u8(1);
                self.f32s(v);
            }
            None => self.u8(0),
        }
    }
    fn str(&mut self, s: &str) {
        self.bytes(s.as_bytes());
    }
    /// Leaf tints (ADR 0079): the cells' indices, then each tint's hue and lightness.
    fn tints(&mut self, v: &[(u32, Tint)]) {
        self.u32s(&v.iter().map(|t| t.0).collect::<Vec<_>>());
        self.f32s(
            &v.iter()
                .flat_map(|t| [t.1.hue, t.1.lightness])
                .collect::<Vec<_>>(),
        );
    }
    fn arrays(&mut self, m: &MeshArrays) {
        self.f32s(&m.positions);
        self.f32s(&m.normals);
        self.f32s(&m.colors);
        self.f32s(&m.uvs);
        self.f32s(&m.tiles);
        self.f32s(&m.fluids);
        self.f32s(&m.plants);
        self.f32s(&m.bare);
        self.f32s(&m.light);
        self.f32s(&m.flood);
        self.u32s(&m.cracks);
        self.f32s(&m.wet);
        self.u32s(&m.indices);
        self.u32(m.tree_logs);
        self.runs(&m.tree_log_runs);
        self.runs(&m.tree_leaf_runs);
    }
    /// Runs of tree sets (`MeshArrays::tree_log_runs`): each set's anchors, then its count.
    fn runs(&mut self, runs: &[(Vec<[i32; 3]>, u32)]) {
        self.u32(runs.len() as u32);
        for (set, n) in runs {
            self.u32(set.len() as u32);
            set.iter().flatten().for_each(|&v| self.i32(v));
            self.u32(*n);
        }
    }
    fn flat(&mut self, m: &FlatMesh) {
        self.f32s(&m.positions);
        self.f32s(&m.normals);
        self.f32s(&m.colors);
        self.f32s(&m.fluids);
        self.u32s(&m.indices);
    }
}

struct R<'a>(&'a [u8]);

/// A truncated or malformed message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecodeError;

type Res<T> = Result<T, DecodeError>;

impl R<'_> {
    fn take(&mut self, n: usize) -> Res<&[u8]> {
        if self.0.len() < n {
            return Err(DecodeError);
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    fn arr<const N: usize>(&mut self) -> Res<[u8; N]> {
        self.take(N)?.try_into().map_err(|_| DecodeError)
    }
    fn u8(&mut self) -> Res<u8> {
        Ok(self.arr::<1>()?[0])
    }
    fn u32(&mut self) -> Res<u32> {
        Ok(u32::from_le_bytes(self.arr()?))
    }
    fn i32(&mut self) -> Res<i32> {
        Ok(i32::from_le_bytes(self.arr()?))
    }
    fn u64(&mut self) -> Res<u64> {
        Ok(u64::from_le_bytes(self.arr()?))
    }
    fn f64(&mut self) -> Res<f64> {
        Ok(f64::from_le_bytes(self.arr()?))
    }
    fn len(&mut self, size: usize) -> Res<usize> {
        let n = self.u32()? as usize;
        if self.0.len() < n.saturating_mul(size) {
            return Err(DecodeError);
        }
        Ok(n)
    }
    fn u16s(&mut self) -> Res<Vec<u16>> {
        let n = self.len(2)?;
        Ok(self
            .take(n * 2)?
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect())
    }
    fn u32s(&mut self) -> Res<Vec<u32>> {
        let n = self.len(4)?;
        Ok(self
            .take(n * 4)?
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect())
    }
    fn f32s(&mut self) -> Res<Vec<f32>> {
        let n = self.len(4)?;
        Ok(self
            .take(n * 4)?
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect())
    }
    fn bytes(&mut self) -> Res<Vec<u8>> {
        let n = self.len(1)?;
        Ok(self.take(n)?.to_vec())
    }
    fn opt_f32s(&mut self) -> Res<Option<Vec<f32>>> {
        Ok(if self.u8()? == 1 {
            Some(self.f32s()?)
        } else {
            None
        })
    }
    fn tints(&mut self) -> Res<Vec<(u32, Tint)>> {
        let at = self.u32s()?;
        let v = self.f32s()?;
        if v.len() != at.len() * 2 {
            return Err(DecodeError);
        }
        Ok(at
            .into_iter()
            .zip(v.chunks_exact(2))
            .map(|(i, t)| {
                (
                    i,
                    Tint {
                        hue: t[0],
                        lightness: t[1],
                    },
                )
            })
            .collect())
    }
    fn arrays(&mut self) -> Res<MeshArrays> {
        Ok(MeshArrays {
            positions: self.f32s()?,
            normals: self.f32s()?,
            colors: self.f32s()?,
            uvs: self.f32s()?,
            tiles: self.f32s()?,
            fluids: self.f32s()?,
            plants: self.f32s()?,
            bare: self.f32s()?,
            light: self.f32s()?,
            flood: self.f32s()?,
            cracks: self.u32s()?,
            wet: self.f32s()?,
            indices: self.u32s()?,
            tree_logs: self.u32()?,
            tree_log_runs: self.runs()?,
            tree_leaf_runs: self.runs()?,
        })
    }
    fn runs(&mut self) -> Res<Vec<(Vec<[i32; 3]>, u32)>> {
        let n = self.u32()? as usize;
        let mut runs = Vec::with_capacity(n.min(1 << 16));
        for _ in 0..n {
            let k = self.u32()? as usize;
            let mut set = Vec::with_capacity(k.min(64));
            for _ in 0..k {
                set.push([self.i32()?, self.i32()?, self.i32()?]);
            }
            runs.push((set, self.u32()?));
        }
        Ok(runs)
    }
    fn flat(&mut self) -> Res<FlatMesh> {
        Ok(FlatMesh {
            positions: self.f32s()?,
            normals: self.f32s()?,
            colors: self.f32s()?,
            fluids: self.f32s()?,
            indices: self.u32s()?,
        })
    }
}

pub fn encode_job(id: u32, job: &Job) -> Vec<u8> {
    let mut w = W::default();
    w.u32(id);
    match job {
        Job::Generate { coord } => {
            w.u8(0);
            [coord.x, coord.y, coord.z]
                .into_iter()
                .for_each(|v| w.i32(v));
        }
        Job::LodBounds { level, i, k } => {
            w.u8(1);
            [*level, *i, *k].into_iter().for_each(|v| w.i32(v));
        }
        Job::StandIn {
            coord,
            water_tops,
            cards,
            plants,
        } => {
            w.u8(15);
            [coord.x, coord.y, coord.z]
                .into_iter()
                .for_each(|v| w.i32(v));
            w.u8(u8::from(*water_tops));
            w.u8(u8::from(*cards));
            w.u8(*plants);
        }
        Job::TownCell { face, i, k } => {
            w.u8(14);
            w.u8(*face);
            w.i32(*i);
            w.i32(*k);
        }
        Job::Lod { coord } => {
            w.u8(2);
            [coord.level, coord.i, coord.j, coord.k]
                .into_iter()
                .for_each(|v| w.i32(v));
        }
        Job::Map {
            x0,
            z0,
            step,
            n,
            face,
            layer,
        } => {
            w.u8(3);
            [*x0, *z0, *step, *n].into_iter().for_each(|v| w.i32(v));
            w.u8(*face);
            w.u8(*layer);
        }
        Job::MeshChunk {
            padded,
            light,
            mirror,
            origin,
            cuts,
            damage,
            ground,
            water_tops,
            cards,
            plants,
            day,
            water_look,
        } => {
            w.u8(4);
            // The message's size up front: one allocation, not a doubling buffer.
            let generated = ground
                .as_ref()
                .map_or(0, |(_, gone, g)| 12 * gone.len() + 2 * g.len());
            let damage_bytes: usize = damage.len() * 64;
            w.0.reserve(
                64 + 2 * padded.len() + light.len() + cuts.len() * 128 + generated + damage_bytes,
            );
            // Bit 0 the mirror, bit 1 no water tops, bit 2 no leaf cards, bit 3 the water blocky
            // (not smooth), bit 4 its edges level (not sloping down to lower ground).
            w.u8(u8::from(*mirror)
                | if *water_tops { 0 } else { 2 }
                | if *cards { 0 } else { 4 }
                | if water_look.smooth { 0 } else { 8 }
                | if water_look.edges { 0 } else { 16 });
            w.u8(*plants);
            w.f64(*day);
            origin.iter().for_each(|v| w.i32(*v));
            w.u16s(padded);
            w.bytes(light);
            w.u32(cuts.len() as u32);
            for (c, cut) in cuts {
                c.iter().for_each(|v| w.i32(*v));
                let f: Vec<f32> = cut
                    .notch
                    .iter()
                    .chain(cut.kerf.iter().flatten())
                    .copied()
                    .collect();
                w.f32s(&f);
                // Its bites (WORK_QUEUE item 26), as the wire writes them.
                let mut bites = Vec::new();
                cut.write_bites(&mut dwell_protocol::bytes::ByteWriter::new(&mut bites));
                w.bytes(&bites);
            }
            match ground {
                None => w.u8(0),
                Some((seed, gone, generated)) => {
                    w.u8(1);
                    w.u64(*seed);
                    w.u32(gone.len() as u32);
                    gone.iter().flatten().for_each(|v| w.i32(*v));
                    w.u16s(generated);
                }
            }
            w.u32(damage.len() as u32);
            for (c, d) in damage {
                c.iter().for_each(|v| w.i32(*v));
                let mut b = Vec::new();
                let mut bw = dwell_protocol::bytes::ByteWriter::new(&mut b);
                d.write_all(&mut bw);
                w.bytes(&b);
            }
        }
        Job::MeshSection {
            cells,
            surface,
            water_drop,
            mirror,
            tints,
            trees,
        } => {
            w.u8(5);
            // Bit 0 the mirror, bit 1 no trees (Graphics → Far trees).
            w.u8(u8::from(*mirror) | if *trees { 0 } else { 2 });
            w.f64(*water_drop);
            w.u16s(cells);
            w.opt_f32s(surface);
            w.tints(tints);
        }
        Job::Registry { payload } => {
            w.u8(6);
            w.bytes(payload);
        }
        Job::CloudNoise {
            detail,
            size,
            z0,
            z1,
        } => {
            w.u8(8);
            w.u8(u8::from(*detail));
            [*size, *z0, *z1].into_iter().for_each(|v| w.u32(v));
        }
        Job::CloudWeather {
            face_b,
            corner,
            seconds,
        } => {
            w.u8(13);
            w.u8(u8::from(*face_b));
            [corner[0], corner[1], *seconds]
                .into_iter()
                .for_each(|v| w.f64(v));
        }
        Job::ImpostorBake { layer, px } => {
            w.u8(9);
            w.u32(*layer);
            w.u32(*px);
        }
        Job::FarTrees { face, x0, z0, size } => {
            w.u8(10);
            w.u8(*face);
            [*x0, *z0, *size].into_iter().for_each(|v| w.i32(v));
        }
        Job::GridLod { grid, coord } => {
            w.u8(11);
            w.u8(*grid);
            [coord.level, coord.i, coord.j, coord.k]
                .into_iter()
                .for_each(|v| w.i32(v));
        }
        Job::GridLodBounds { grid, level, i, k } => {
            w.u8(12);
            w.u8(*grid);
            [*level, *i, *k].into_iter().for_each(|v| w.i32(v));
        }
        Job::LodMap {
            face,
            heights,
            texel_m,
            x0,
            z0,
            w: width,
            h,
        } => {
            w.u8(7);
            w.u8(*face);
            w.u8(u8::from(*heights));
            [*texel_m, *x0, *z0, *width, *h]
                .into_iter()
                .for_each(|v| w.i32(v));
        }
    }
    w.0
}

pub fn decode_job(bytes: &[u8]) -> Result<(u32, Job), DecodeError> {
    let mut r = R(bytes);
    let id = r.u32()?;
    let job = match r.u8()? {
        0 => Job::Generate {
            coord: ChunkCoord {
                x: r.i32()?,
                y: r.i32()?,
                z: r.i32()?,
            },
        },
        1 => Job::LodBounds {
            level: r.i32()?,
            i: r.i32()?,
            k: r.i32()?,
        },
        2 => Job::Lod {
            coord: LodCoord::new(r.i32()?, r.i32()?, r.i32()?, r.i32()?),
        },
        3 => Job::Map {
            x0: r.i32()?,
            z0: r.i32()?,
            step: r.i32()?,
            n: r.i32()?,
            face: r.u8()?,
            layer: r.u8()?,
        },
        4 => {
            let bits = r.u8()?;
            let (mirror, water_tops, cards) = (bits & 1 != 0, bits & 2 == 0, bits & 4 == 0);
            let water_look = crate::jobs::WaterLook {
                smooth: bits & 8 == 0,
                edges: bits & 16 == 0,
            };
            let plants = r.u8()?;
            let day = r.f64()?;
            let origin = [r.i32()?, r.i32()?, r.i32()?];
            let padded = r.u16s()?;
            let light = r.bytes()?;
            let n = r.u32()? as usize;
            let mut cuts = Vec::with_capacity(n.min(4096));
            for _ in 0..n {
                let c = [r.i32()?, r.i32()?, r.i32()?];
                let f = r.f32s()?;
                if f.len() != 12 {
                    return Err(DecodeError);
                }
                let mut cut = dwell_protocol::chopping::Cut::default();
                cut.notch.copy_from_slice(&f[..4]);
                for (k, v) in cut.kerf.iter_mut().flatten().enumerate() {
                    *v = f[4 + k];
                }
                let bites = r.bytes()?;
                let mut br = dwell_protocol::bytes::ByteReader::new(&bites);
                cut.read_bites(&mut br);
                if !(br.ok() && br.at_end()) {
                    return Err(DecodeError);
                }
                cuts.push((c, cut));
            }
            let ground = match r.u8()? {
                0 => None,
                1 => {
                    let seed = r.u64()?;
                    let n = r.u32()? as usize;
                    let mut gone = Vec::with_capacity(n.min(4096));
                    for _ in 0..n {
                        gone.push([r.i32()?, r.i32()?, r.i32()?]);
                    }
                    Some((seed, gone, r.u16s()?))
                }
                _ => return Err(DecodeError),
            };
            let n = r.u32()? as usize;
            let mut damage = Vec::with_capacity(n.min(4096));
            for _ in 0..n {
                let c = [r.i32()?, r.i32()?, r.i32()?];
                let b = r.bytes()?;
                let mut br = dwell_protocol::bytes::ByteReader::new(&b);
                let d = dwell_protocol::damage::DamageView::read_all(&mut br);
                if !(br.ok() && br.at_end()) {
                    return Err(DecodeError);
                }
                damage.push((c, d));
            }
            Job::MeshChunk {
                mirror,
                origin,
                padded,
                light,
                cuts,
                damage,
                ground,
                water_tops,
                cards,
                plants,
                day,
                water_look,
            }
        }
        5 => {
            let bits = r.u8()?;
            let (mirror, trees) = (bits & 1 != 0, bits & 2 == 0);
            let water_drop = r.f64()?;
            Job::MeshSection {
                mirror,
                trees,
                water_drop,
                cells: r.u16s()?,
                surface: r.opt_f32s()?,
                tints: r.tints()?,
            }
        }
        6 => Job::Registry {
            payload: r.bytes()?,
        },
        7 => Job::LodMap {
            face: r.u8()?,
            heights: r.u8()? == 1,
            texel_m: r.i32()?,
            x0: r.i32()?,
            z0: r.i32()?,
            w: r.i32()?,
            h: r.i32()?,
        },
        8 => Job::CloudNoise {
            detail: r.u8()? == 1,
            size: r.u32()?,
            z0: r.u32()?,
            z1: r.u32()?,
        },
        9 => Job::ImpostorBake {
            layer: r.u32()?,
            px: r.u32()?,
        },
        10 => Job::FarTrees {
            face: r.u8()?,
            x0: r.i32()?,
            z0: r.i32()?,
            size: r.i32()?,
        },
        11 => Job::GridLod {
            grid: r.u8()?,
            coord: LodCoord::new(r.i32()?, r.i32()?, r.i32()?, r.i32()?),
        },
        12 => Job::GridLodBounds {
            grid: r.u8()?,
            level: r.i32()?,
            i: r.i32()?,
            k: r.i32()?,
        },
        15 => Job::StandIn {
            coord: ChunkCoord::new(r.i32()?, r.i32()?, r.i32()?),
            water_tops: r.u8()? == 1,
            cards: r.u8()? == 1,
            plants: r.u8()?,
        },
        14 => Job::TownCell {
            face: r.u8()?,
            i: r.i32()?,
            k: r.i32()?,
        },
        13 => Job::CloudWeather {
            face_b: r.u8()? == 1,
            corner: [r.f64()?, r.f64()?],
            seconds: r.f64()?,
        },
        _ => return Err(DecodeError),
    };
    Ok((id, job))
}

pub fn encode_output(id: u32, out: &Output) -> Vec<u8> {
    let mut w = W::default();
    w.u32(id);
    match out {
        Output::Chunk { voxels, hash } => {
            w.u8(0);
            w.u64(*hash);
            w.u16s(voxels);
        }
        Output::Bounds(b) => {
            w.u8(1);
            [b.lo, b.hi, b.lo_b, b.hi_b]
                .into_iter()
                .for_each(|v| w.f64(v));
            w.u8(u8::from(b.any_inside) | (u8::from(b.bifacial) << 1));
        }
        Output::Lod {
            cells,
            surface,
            surface_b,
            tints,
        } => {
            w.u8(2);
            w.u16s(cells);
            w.opt_f32s(surface);
            w.opt_f32s(surface_b);
            w.tints(tints);
        }
        Output::Town(site) => {
            w.u8(13);
            match site {
                Some(v) => {
                    w.u8(1);
                    v.iter().for_each(|&x| w.i32(x));
                }
                None => w.u8(0),
            }
        }
        Output::Map(bytes) => {
            w.u8(3);
            match bytes {
                Some(b) => {
                    w.u8(1);
                    w.bytes(b);
                }
                None => w.u8(0),
            }
        }
        Output::ChunkMesh(m) => {
            w.u8(4);
            w.arrays(&m.opaque);
            w.arrays(&m.transparent);
            w.arrays(&m.cutout);
            match &m.water {
                Some(t) => {
                    w.u8(1 | if t.face_b { 2 } else { 0 });
                    w.f32s(&[t.fluid]);
                    w.f32s(&t.levels);
                    w.f32s(&t.lights);
                }
                None => w.u8(0),
            }
            // The ground densities (ADR 0074 B5): each kind's four corners.
            w.f32s(&m.ground.corners.concat());
        }
        Output::SectionMesh(m) => {
            w.u8(5);
            w.flat(&m.opaque);
            w.flat(&m.water);
            m.skirts.iter().for_each(|s| w.flat(s));
        }
        Output::Failed(e) => {
            w.u8(6);
            w.str(e);
        }
        Output::Done => w.u8(7),
        Output::LodMap(bytes) => {
            w.u8(8);
            match bytes {
                Some(b) => {
                    w.u8(1);
                    w.bytes(b);
                }
                None => w.u8(0),
            }
        }
        Output::CloudNoise(b) => {
            w.u8(9);
            w.bytes(b);
        }
        Output::CloudWeather {
            face_b,
            corner,
            texels,
        } => {
            w.u8(12);
            w.u8(u8::from(*face_b));
            corner.iter().for_each(|&v| w.f64(v));
            w.bytes(texels);
        }
        Output::Impostor {
            centre_y,
            radius,
            albedo,
            normal_depth,
        } => {
            w.u8(10);
            w.u32(centre_y.to_bits());
            w.u32(radius.to_bits());
            w.bytes(albedo);
            w.bytes(normal_depth);
        }
        Output::FarTrees(trees) => {
            w.u8(11);
            w.u32(trees.len() as u32);
            for t in trees {
                t.anchor.into_iter().for_each(|v| w.i32(v));
                w.u32(u32::from(t.species));
                w.u32(t.seed);
                w.u32(t.stage);
                t.stem.into_iter().for_each(|v| w.i32(v));
                w.u8(t.stem_cells);
                t.columns.into_iter().for_each(|v| w.i32(v));
                t.rows.into_iter().for_each(|v| w.i32(v));
            }
        }
    }
    w.0
}

pub fn decode_output(bytes: &[u8]) -> Result<(u32, Output), DecodeError> {
    let mut r = R(bytes);
    let id = r.u32()?;
    let out = match r.u8()? {
        0 => {
            let hash = r.u64()?;
            Output::Chunk {
                hash,
                voxels: r.u16s()?,
            }
        }
        1 => {
            let (lo, hi, lo_b, hi_b) = (r.f64()?, r.f64()?, r.f64()?, r.f64()?);
            let f = r.u8()?;
            Output::Bounds(LodBounds {
                lo,
                hi,
                lo_b,
                hi_b,
                any_inside: f & 1 != 0,
                bifacial: f & 2 != 0,
            })
        }
        2 => Output::Lod {
            cells: r.u16s()?,
            surface: r.opt_f32s()?,
            surface_b: r.opt_f32s()?,
            tints: r.tints()?,
        },
        3 => Output::Map(if r.u8()? == 1 { Some(r.bytes()?) } else { None }),
        4 => {
            let (opaque, transparent, cutout) = (r.arrays()?, r.arrays()?, r.arrays()?);
            let bits = r.u8()?;
            let water = if bits & 1 != 0 {
                let fluid = *r.f32s()?.first().ok_or(DecodeError)?;
                Some(dwell_mesh::heightfield::WaterTile {
                    fluid,
                    levels: r.f32s()?,
                    lights: r.f32s()?,
                    face_b: bits & 2 != 0,
                })
            } else {
                None
            };
            let corners = r.f32s()?;
            if corners.len() % 4 != 0 {
                return Err(DecodeError);
            }
            let ground = dwell_world::ground::GroundDensity {
                corners: corners
                    .chunks_exact(4)
                    .map(|c| [c[0], c[1], c[2], c[3]])
                    .collect(),
            };
            Output::ChunkMesh(Box::new(ChunkMeshes {
                opaque,
                transparent,
                cutout,
                water,
                ground,
            }))
        }
        5 => {
            let (opaque, water) = (r.flat()?, r.flat()?);
            let mut skirts: [FlatMesh; 6] = Default::default();
            for s in &mut skirts {
                *s = r.flat()?;
            }
            Output::SectionMesh(Box::new(SectionMeshes {
                opaque,
                water,
                skirts,
            }))
        }
        6 => Output::Failed(String::from_utf8_lossy(&r.bytes()?).into_owned()),
        7 => Output::Done,
        8 => Output::LodMap(if r.u8()? == 1 { Some(r.bytes()?) } else { None }),
        9 => Output::CloudNoise(r.bytes()?),
        12 => Output::CloudWeather {
            face_b: r.u8()? == 1,
            corner: [r.f64()?, r.f64()?],
            texels: r.bytes()?,
        },
        13 => Output::Town(if r.u8()? == 1 {
            Some([r.i32()?, r.i32()?, r.i32()?])
        } else {
            None
        }),
        10 => Output::Impostor {
            centre_y: f32::from_bits(r.u32()?),
            radius: f32::from_bits(r.u32()?),
            albedo: r.bytes()?,
            normal_depth: r.bytes()?,
        },
        11 => {
            let n = r.u32()? as usize;
            let mut trees = Vec::with_capacity(n.min(1 << 16));
            for _ in 0..n {
                trees.push(dwell_worldgen::impostor::FarTree {
                    anchor: [r.i32()?, r.i32()?, r.i32()?],
                    species: r.u32()? as u16,
                    seed: r.u32()?,
                    stage: r.u32()?,
                    stem: [r.i32()?, r.i32()?, r.i32()?],
                    stem_cells: r.u8()?,
                    columns: [r.i32()?, r.i32()?, r.i32()?, r.i32()?],
                    rows: [r.i32()?, r.i32()?],
                });
            }
            Output::FarTrees(trees)
        }
        _ => return Err(DecodeError),
    };
    Ok((id, out))
}

#[cfg(test)]
mod tests {
    use super::super::Runner;
    use super::*;
    use dwell_world::GENERATOR_TERRAIN;

    #[test]
    fn a_mesh_job_is_written_into_one_buffer_sized_up_front() {
        // BUGS.md #72: the sky volume (44 × 64 × 44 cells, 248 KB) pushed a value at a time into a
        // doubling buffer made `encode_job` a tenth of the main thread's loading work on a phone.
        let n = dwell_world::SKY_VOLUME;
        let job = Job::MeshChunk {
            padded: (0..n).map(|i| i as u16).collect(),
            light: vec![0xf3; dwell_mesh::PADDED_VOLUME],
            mirror: false,
            origin: [0, 0, 0],
            cuts: Vec::new(),
            damage: Vec::new(),
            ground: Some((7, vec![[1, 2, 3]], vec![5; n])),
            water_tops: true,
            cards: true,
            plants: 100,
            day: 2.5,
            water_look: crate::jobs::WaterLook::default(),
        };
        let out = encode_job(9, &job);
        assert!(
            out.capacity() - out.len() <= 4096,
            "{} B written into a {} B buffer: it grew as it went",
            out.len(),
            out.capacity()
        );
        let (id, back) = decode_job(&out).expect("decodes");
        assert_eq!(id, 9);
        let Job::MeshChunk { padded, ground, .. } = back else {
            panic!("a mesh job");
        };
        assert_eq!(padded.len(), n);
        assert_eq!(padded[1234], 1234);
        assert_eq!(ground.map(|g| g.2.len()), Some(n));
    }

    // both-faces: the round trip carries face B's flag (and face A's in other jobs) as data.
    #[test]
    fn every_job_and_result_round_trips() {
        let r = Runner::world(GENERATOR_TERRAIN, 7);
        let jobs = [
            Job::Generate {
                coord: ChunkCoord { x: 0, y: -1, z: 0 },
            },
            Job::TownCell {
                face: 1,
                i: -3,
                k: 2,
            },
            Job::StandIn {
                coord: ChunkCoord { x: 0, y: -1, z: 0 },
                water_tops: true,
                cards: false,
                plants: 2,
            },
            Job::LodBounds {
                level: 3,
                i: -2,
                k: 5,
            },
            Job::Lod {
                coord: dwell_lod::grid::section_at(3, [0.0, 0.0, 0.0]),
            },
            Job::Map {
                x0: -10,
                z0: 4,
                step: 8,
                n: 4,
                face: 1,
                layer: 2,
            },
            Job::Registry {
                payload: dwell_blocks::sync::extension_payload(),
            },
            Job::LodMap {
                face: 1,
                heights: true,
                texel_m: 64,
                x0: -3,
                z0: 2,
                w: 5,
                h: 2,
            },
            Job::CloudNoise {
                detail: true,
                size: 16,
                z0: 3,
                z1: 9,
            },
            Job::CloudWeather {
                face_b: true,
                corner: [-32768.5, 1024.25],
                seconds: 12345.678,
            },
            Job::ImpostorBake { layer: 17, px: 64 },
            Job::FarTrees {
                face: 1,
                x0: -128,
                z0: 64,
                size: 64,
            },
            Job::GridLod {
                grid: 1,
                coord: dwell_lod::grid::section_at(5, [100.0, 0.0, -40.0]),
            },
            Job::GridLodBounds {
                grid: 2,
                level: 6,
                i: 1,
                k: -3,
            },
        ];
        let mut jobs = jobs.to_vec();
        jobs.push(Job::MeshChunk {
            padded: vec![1; dwell_mesh::PADDED_VOLUME],
            light: vec![0xf3; dwell_mesh::PADDED_VOLUME],
            mirror: true,
            origin: [-32, 64, 96],
            cuts: vec![([1, 2, 3], {
                let mut c = dwell_protocol::chopping::Cut::default();
                c.notch[2] = 0.25;
                c.kerf[2][1] = 0.04;
                // Its bites go to the worker too (WORK_QUEUE item 26).
                let look = dwell_protocol::chopping::BITE_LOOK;
                c.bite(1, 2, 1, 0.3, &look);
                c.bite(1, 2, 1, 0.3, &look);
                c
            })],
            damage: vec![(
                [4, 5, 6],
                dwell_protocol::damage::DamageView {
                    fraction: 140,
                    marks: vec![dwell_protocol::damage::HitMark::at(2, [10, 255, 0])],
                },
            )],
            ground: Some((0x1234_5678_9abc, vec![[1, 2, 3], [4, 5, 6]], vec![3, 4])),
            water_tops: false,
            cards: false,
            plants: 37,
            day: 2.5,
            water_look: crate::jobs::WaterLook::default(),
        });
        jobs.push(Job::MeshSection {
            cells: vec![1; dwell_world::lod::VOLUME],
            surface: None,
            water_drop: 0.125,
            mirror: false,
            tints: vec![
                (
                    7,
                    Tint {
                        hue: 0.02,
                        lightness: 0.9,
                    },
                ),
                (40, Tint::NONE),
            ],
            trees: false,
        });
        for (n, job) in jobs.into_iter().enumerate() {
            let id = 1000 + n as u32;
            assert_eq!(
                decode_job(&encode_job(id, &job)).unwrap(),
                (id, job.clone())
            );
            let out = r.run(job);
            assert!(!matches!(out, Output::Failed(_)), "{out:?}");
            assert_eq!(decode_output(&encode_output(id, &out)).unwrap(), (id, out));
        }
        // A mesh's ground densities (ADR 0074 B5) come back to the crosshair.
        let meshed = Output::ChunkMesh(Box::new(ChunkMeshes {
            ground: dwell_world::ground::GroundDensity {
                corners: vec![[0.0, 0.5, 1.0, 3.0], [1.0; 4]],
            },
            ..ChunkMeshes::default()
        }));
        assert_eq!(
            decode_output(&encode_output(4, &meshed)).unwrap(),
            (4, meshed)
        );
        let failed = Output::Failed("nope".into());
        assert_eq!(
            decode_output(&encode_output(3, &failed)).unwrap(),
            (3, failed)
        );
        let noise = Output::CloudNoise(vec![1, 2, 3, 250]);
        assert_eq!(
            decode_output(&encode_output(5, &noise)).unwrap(),
            (5, noise)
        );
        let weather = Output::CloudWeather {
            face_b: true,
            corner: [-4096.0, 81920.5],
            texels: vec![128, 7, 0, 255],
        };
        assert_eq!(
            decode_output(&encode_output(6, &weather)).unwrap(),
            (6, weather)
        );
        let baked = Output::Impostor {
            centre_y: 6.25,
            radius: 7.5,
            albedo: vec![9, 8, 7, 255],
            normal_depth: vec![128, 255, 128, 3],
        };
        assert_eq!(
            decode_output(&encode_output(6, &baked)).unwrap(),
            (6, baked)
        );
        let trees = Output::FarTrees(vec![dwell_worldgen::impostor::FarTree {
            anchor: [-5, 130, 77],
            species: 2,
            seed: 0xdead_beef,
            stage: 6,
            stem: [-6, 130, 77],
            stem_cells: 9,
            columns: [-12, 70, 2, 84],
            rows: [128, 170],
        }]);
        assert_eq!(
            decode_output(&encode_output(7, &trees)).unwrap(),
            (7, trees)
        );
    }

    #[test]
    fn truncated_messages_are_errors_not_panics() {
        let bytes = encode_job(
            1,
            &Job::MeshChunk {
                padded: vec![0; 100],
                light: vec![7; 10],
                mirror: false,
                origin: [0; 3],
                cuts: Vec::new(),
                damage: Vec::new(),
                ground: Some((7, vec![[1, 2, 3]], vec![9])),
                water_tops: true,
                cards: true,
                plants: 100,
                day: 2.5,
                // blocky, edges level: the two switches' bits round-trip
                water_look: crate::jobs::WaterLook {
                    smooth: false,
                    edges: false,
                },
            },
        );
        for n in 0..bytes.len() {
            assert_eq!(decode_job(&bytes[..n]), Err(DecodeError));
        }
    }
}
