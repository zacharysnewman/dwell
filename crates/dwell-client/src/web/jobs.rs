//! Background jobs in Web Workers (ARCHITECTURE.md §5.1, ADR 0007): each worker loads this same
//! WASM module and runs a [`JobWorker`]; the main thread's [`WebJobs`] posts encoded jobs to a
//! worker of their kind (a generation job to its column's, `dwell_world::affinity`, else the least
//! busy) and collects the encoded results. No `SharedArrayBuffer`:
//! every job and result is one transferred buffer.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use js_sys::{Array, Function, Object, Reflect, Uint8Array};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{MessageEvent, Worker};

use crate::jobs::codec::{decode_job, decode_output, encode_job, encode_output};
use crate::jobs::{Job, Output, Runner};
use crate::pool::Jobs;
use dwell_world::affinity;

/// A worker's job runner (called by the worker script).
#[wasm_bindgen]
pub struct JobWorker {
    runner: Runner,
}

#[wasm_bindgen]
impl JobWorker {
    /// A worker for a world (generation and meshing).
    pub fn world(generator_version: u32, world_seed: u64) -> JobWorker {
        Self {
            runner: Runner::world(generator_version, world_seed),
        }
    }
    /// A worker for a world whose LOD has the colour map's river valleys (`?lodmap=on`).
    #[wasm_bindgen(js_name = worldWithValleys)]
    pub fn world_with_valleys(generator_version: u32, world_seed: u64) -> JobWorker {
        Self {
            runner: Runner::world_with(
                generator_version,
                world_seed,
                Some(dwell_look::lod_map::LOD_MAP.valley_margin_m),
            ),
        }
    }
    /// A worker for a world of size `radius_scale` (BIG_MAP.md M2b; none or 1: today's), with the
    /// LOD colour map's river valleys when `valleys`.
    #[wasm_bindgen(js_name = worldSized)]
    pub fn world_sized(
        generator_version: u32,
        world_seed: u64,
        radius_scale: Option<u32>,
        valleys: bool,
    ) -> JobWorker {
        Self {
            runner: Runner::world_sized(
                generator_version,
                world_seed,
                dwell_protocol::world_size::WorldSize::playable(radius_scale),
                valleys.then_some(dwell_look::lod_map::LOD_MAP.valley_margin_m),
            ),
        }
    }
    /// A worker that only meshes.
    pub fn mesher() -> JobWorker {
        Self {
            runner: Runner::mesher(),
        }
    }
    /// Runs one encoded job; returns the encoded result.
    pub fn run(&self, bytes: &[u8]) -> Vec<u8> {
        match decode_job(bytes) {
            Ok((id, job)) => encode_output(id, &self.runner.run(job)),
            Err(_) => encode_output(0, &Output::Failed("malformed job".into())),
        }
    }
}

struct WorkerSlot {
    worker: Worker,
    busy: usize,
    /// The worker's WebAssembly memory (bytes), as it last reported it.
    memory: Rc<std::cell::Cell<f64>>,
    _onmessage: Closure<dyn FnMut(MessageEvent)>,
}

/// What a worker's result calls, once the pool has set it ([`Jobs::on_done`]).
type Waker = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

/// Jobs run by two sets of workers: generation (with the world) and meshing.
pub struct WebJobs {
    slots: [Vec<WorkerSlot>; 2],
    /// Which slot runs each job: (id, kind, slot).
    running: Vec<(u32, usize, usize)>,
    done: Rc<RefCell<VecDeque<Vec<u8>>>>,
    /// Called after a result arrives ([`Jobs::on_done`]).
    wake: Waker,
    /// The generation workers' world (version, seed, size) and LOD valleys, for a re-init.
    world: (u32, u64, dwell_protocol::world_size::WorldSize),
    valleys: bool,
}

/// The generation workers' `init` message: the world they generate and its maps.
fn generation_init(
    world: (u32, u64, dwell_protocol::world_size::WorldSize),
    maps: &[Uint8Array],
    valleys: bool,
) -> Result<Object, JsValue> {
    let init = Object::new();
    Reflect::set(&init, &"t".into(), &"init".into())?;
    Reflect::set(&init, &"generatorVersion".into(), &world.0.into())?;
    Reflect::set(
        &init,
        &"worldSeed".into(),
        &js_sys::BigInt::from(world.1).into(),
    )?;
    // The world's size (BIG_MAP.md M2b): only a bigger world's, so 1×'s message is as before.
    if !world.2.is_default() {
        Reflect::set(&init, &"radiusScale".into(), &world.2.radius_scale.into())?;
    }
    // The world's maps (ADR 0049), copied to each worker, which installs them before making its
    // generator.
    let list = Array::new();
    for m in maps {
        list.push(m);
    }
    Reflect::set(&init, &"maps".into(), &list)?;
    Reflect::set(&init, &"lodValleys".into(), &valleys.into())?;
    Ok(init)
}

impl WebJobs {
    /// `make_worker` creates a worker running the job worker script; `world` is the generator
    /// version, seed and size every worker loads (generation and meshing), `maps` its world maps'
    /// bytes.
    pub fn new(
        make_worker: &Function,
        generators: usize,
        meshers: usize,
        world: (u32, u64, dwell_protocol::world_size::WorldSize),
        maps: &[Uint8Array],
        valleys: bool,
    ) -> Result<Self, JsValue> {
        let done: Rc<RefCell<VecDeque<Vec<u8>>>> = Rc::default();
        let wake: Waker = Rc::default();
        let mut slots: [Vec<WorkerSlot>; 2] = Default::default();
        for (kind, count) in [(0usize, generators.max(1)), (1, meshers.max(1))] {
            for _ in 0..count {
                let worker: Worker = make_worker.call0(&JsValue::NULL)?.dyn_into()?;
                let sink = done.clone();
                let waker = wake.clone();
                let memory: Rc<std::cell::Cell<f64>> = Rc::default();
                let reported = memory.clone();
                let onmessage = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
                    let data = e.data();
                    if data.is_instance_of::<js_sys::ArrayBuffer>() {
                        sink.borrow_mut().push_back(Uint8Array::new(&data).to_vec());
                        let w = waker.borrow().clone();
                        if let Some(w) = w {
                            w();
                        }
                    } else if let Some(bytes) = Reflect::get(&data, &"memory".into())
                        .ok()
                        .and_then(|m| m.as_f64())
                    {
                        reported.set(bytes);
                    }
                });
                worker.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));
                // Both kinds load the world: a chunk mesh job reads its trees from the generator
                // its worker runs, which leaves and logs they grew and their leaf tints (ADR 0079,
                // BUGS.md #197). Meshing workers loaded none (Phase 24e's split, from before
                // those), so in the page no chunk's trees were handed over to their billboards:
                // every real trunk and leaf drew under its tree's billboard (BUGS.md #255).
                let init = generation_init(world, maps, valleys)?;
                worker.post_message(&init)?;
                slots[kind].push(WorkerSlot {
                    worker,
                    busy: 0,
                    memory,
                    _onmessage: onmessage,
                });
            }
        }
        Ok(Self {
            slots,
            running: Vec::new(),
            done,
            wake,
            world,
            valleys,
        })
    }
}

impl Jobs for WebJobs {
    /// Each worker's WebAssembly memory (bytes): generation workers, then meshing ones.
    fn memory(&self) -> Vec<f64> {
        self.slots
            .iter()
            .flatten()
            .map(|s| s.memory.get())
            .collect()
    }
    fn on_done(&mut self, wake: Rc<dyn Fn()>) {
        *self.wake.borrow_mut() = Some(wake);
    }
    fn install_maps(&mut self, maps: &[Vec<u8>]) {
        let maps: Vec<Uint8Array> = maps.iter().map(|m| Uint8Array::from(&m[..])).collect();
        let Ok(init) = generation_init(self.world, &maps, self.valleys) else {
            return;
        };
        for slot in &self.slots[0] {
            let _ = slot.worker.post_message(&init);
        }
    }
    fn capacity(&self, mesh: bool) -> usize {
        // Two per worker: one running, one already there when it finishes.
        2 * self.slots[usize::from(mesh)].len()
    }
    fn submit(&mut self, id: u32, job: Job) {
        let kind = usize::from(job.is_mesh());
        let slots = &mut self.slots[kind];
        if slots.is_empty() {
            return;
        }
        // A column's generation jobs to one worker, which keeps the columns it works out
        // (`dwell_world::affinity`), unless that one has its two already; else the least busy.
        let busy: Vec<usize> = slots.iter().map(|s| s.busy).collect();
        let own = job
            .column()
            .map(|(level, x, z)| affinity::worker_for(level, x, z, slots.len()));
        let at = affinity::pick_worker(&busy, own, 2);
        let slot = &mut slots[at];
        slot.busy += 1;
        self.running.push((id, kind, at));
        let bytes = Uint8Array::from(&encode_job(id, &job)[..]);
        let buffer = bytes.buffer();
        let _ = slot
            .worker
            .post_message_with_transfer(&buffer, &Array::of1(&buffer));
    }
    fn broadcast(&mut self, job: Job) {
        // Id 0 is never a pool job: its results are dropped.
        let bytes = encode_job(0, &job);
        for slot in self.slots.iter().flatten() {
            let buffer = Uint8Array::from(&bytes[..]).buffer();
            let _ = slot
                .worker
                .post_message_with_transfer(&buffer, &Array::of1(&buffer));
        }
    }
    fn poll(&mut self) -> Vec<(u32, Output)> {
        let mut out = Vec::new();
        while let Some(bytes) = self.done.borrow_mut().pop_front() {
            let Ok((id, output)) = decode_output(&bytes) else {
                continue;
            };
            if let Some(at) = self.running.iter().position(|r| r.0 == id) {
                let (_, kind, slot) = self.running.swap_remove(at);
                self.slots[kind][slot].busy -= 1;
            }
            out.push((id, output));
        }
        out
    }
}

impl Drop for WebJobs {
    fn drop(&mut self) {
        for s in self.slots.iter().flatten() {
            s.worker.terminate();
        }
    }
}
