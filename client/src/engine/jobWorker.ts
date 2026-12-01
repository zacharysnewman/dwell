// A job worker (ARCHITECTURE.md §5.1, ADR 0007): its own instance of the Rust client's WASM runs
// the jobs the main thread's pool posts (generation, LOD sections, the map, meshing), one
// transferred buffer each way (web/jobs.rs).
// The same script builds a world map on its own (`buildMap`, ADR 0049): a worker the page starts
// for one face's map and ends once it has the bytes.
import { JobWorker, LightWorker, buildWorldMap, installWorldMap, loadWasm } from './wasm';

type Init = {
  t: 'init';
  generatorVersion?: number;
  worldSeed?: bigint;
  /** The world's maps (faces A and B), installed before the world's generator is made. */
  maps?: Uint8Array[];
  /** The LOD colour map's river valleys in this world's LOD sections (`?lodmap=on`). */
  lodValleys?: boolean;
  /** The world's size's radius scale (BIG_MAP.md M2b); absent: today's. */
  radiusScale?: number;
};
/**
 * Makes this worker the page's light worker (owner, 2026-12-01: "Light worker";
 * `dwell_world::light_remote`): the flood light, worked out on the page's batches (web/light_worker.rs).
 */
type Light = { t: 'light'; maps?: Uint8Array[] };
type BuildMap = {
  t: 'buildMap';
  seed: bigint;
  face: number;
  worldgen?: string;
  /** A bigger world's map (BIG_MAP.md M2b); absent or 1: today's. */
  radiusScale?: number;
};

interface WorkerScope {
  postMessage(
    message:
      | ArrayBuffer
      | { memory: number }
      | { map?: Uint8Array; error?: string }
      | { step: number; fraction: number },
    transfer?: Transferable[],
  ): void;
  onmessage: ((e: MessageEvent<ArrayBuffer | Init | BuildMap | Light>) => void) | null;
}
const scope = self as unknown as WorkerScope;

let worker: JobWorker | null = null;
const queued: ArrayBuffer[] = [];
/** As the page's light worker: its light, and whether this worker is one. */
let light: LightWorker | null = null;
let lightMode = false;

function runLight(l: LightWorker, batch: ArrayBuffer): void {
  if (!l.receive(new Uint8Array(batch)))
    console.warn('Dwell: the light worker got a batch it cannot read');
  const out = l.work();
  if (out.length > 0) scope.postMessage(out.buffer as ArrayBuffer, [out.buffer as ArrayBuffer]);
}

let memory: WebAssembly.Memory | null = null;
let reported = 0;

function run(w: JobWorker, job: ArrayBuffer): void {
  const out = w.run(new Uint8Array(job));
  scope.postMessage(out.buffer as ArrayBuffer, [out.buffer as ArrayBuffer]);
  // The module's memory grows, never shrinks: say when it has (the F3 memory line).
  const bytes = memory?.buffer.byteLength ?? 0;
  if (bytes !== reported) {
    reported = bytes;
    scope.postMessage({ memory: bytes });
  }
}

scope.onmessage = (e) => {
  const msg = e.data;
  if (msg instanceof ArrayBuffer) {
    if (lightMode) {
      if (light) runLight(light, msg);
      else queued.push(msg);
    } else if (worker) run(worker, msg);
    else queued.push(msg);
    return;
  }
  if (msg.t === 'light') {
    lightMode = true;
    void loadWasm().then(() => {
      for (const map of msg.maps ?? []) installWorldMap(map);
      const l = new LightWorker();
      light = l;
      for (const b of queued.splice(0)) runLight(l, b);
    });
    return;
  }
  if (msg.t === 'buildMap') {
    void loadWasm().then(() => {
      try {
        const map = buildWorldMap(
          msg.seed,
          msg.face,
          msg.worldgen || undefined,
          msg.radiusScale ?? undefined,
          // Each step as it runs (BUGS.md #91): the loading screen's "rivers (5/6)".
          (step: number, fraction: number) => {
            scope.postMessage({ step, fraction });
          },
        );
        scope.postMessage({ map }, [map.buffer as ArrayBuffer]);
      } catch (err) {
        scope.postMessage({ error: err instanceof Error ? err.message : String(err) });
      }
    });
    return;
  }
  void loadWasm().then((exports) => {
    memory = (exports as { memory?: WebAssembly.Memory }).memory ?? null;
    for (const map of msg.maps ?? []) installWorldMap(map);
    const w =
      msg.generatorVersion === undefined || msg.worldSeed === undefined
        ? JobWorker.mesher()
        : msg.radiusScale !== undefined && msg.radiusScale !== 1
          ? JobWorker.worldSized(
              msg.generatorVersion,
              msg.worldSeed,
              msg.radiusScale,
              msg.lodValleys === true,
            )
          : msg.lodValleys
            ? JobWorker.worldWithValleys(msg.generatorVersion, msg.worldSeed)
            : JobWorker.world(msg.generatorVersion, msg.worldSeed);
    worker = w;
    for (const job of queued.splice(0)) run(w, job);
  });
};
