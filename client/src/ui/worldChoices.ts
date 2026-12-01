// The worlds the New world form offers besides the build's terrain (0.52.64): the world files in
// shared/worldgen/worlds/*.json that carry `newWorld` (a label and a line, checked by gen.mjs). A
// world made from one records the file's name as its worldgen config (`WorldMeta.worldgen`), so it
// reopens on the same ground and its guests get the config at join (`WorldgenRequest`, 0.52.38).

/** A world file the New world form offers. */
export interface WorldChoice {
  /** The world file's name (`test:starter`): the world's `worldgen`. */
  name: string;
  label: string;
  description: string;
}

interface WorldFile {
  name?: unknown;
  newWorld?: { label?: unknown; description?: unknown };
}

/** The offered worlds among `files`, by label. */
export function choicesOf(files: readonly WorldFile[]): WorldChoice[] {
  const out: WorldChoice[] = [];
  for (const f of files) {
    const n = f.newWorld;
    if (typeof f.name !== 'string' || !n || typeof n.label !== 'string') continue;
    out.push({
      name: f.name,
      label: n.label,
      description: typeof n.description === 'string' ? n.description : '',
    });
  }
  return out.sort((a, b) => a.label.localeCompare(b.label));
}

/** A scene file (shared/theater/scenes, `dwell-sim` scene.rs) offered as a playground world. */
interface SceneFile {
  name?: unknown;
  newWorld?: { label?: unknown; description?: unknown };
}

/** The prefix of a playground's choice name: `scene:dam_playground`. */
export const SCENE_PREFIX = 'scene:';

/**
 * The scenes offered as playground worlds (owner, 2026-11-30: the dam playground): a flat world the
 * scene is built on once, at its first open (`WorldMeta.scene`).
 */
export function sceneChoicesOf(files: readonly SceneFile[]): WorldChoice[] {
  return choicesOf(
    files.map((f) => ({
      ...(typeof f.name === 'string' ? { name: SCENE_PREFIX + f.name } : {}),
      ...(f.newWorld ? { newWorld: f.newWorld } : {}),
    })),
  );
}

/** The build's scene files by name (their text is what the local server builds). */
export const SCENES: Readonly<Record<string, unknown>> = Object.fromEntries(
  Object.values(
    import.meta.glob<SceneFile>('../../../shared/theater/scenes/*.json', {
      eager: true,
      import: 'default',
    }),
  ).map((f) => [String(f.name), f]),
);

/** The build's offered worlds: the world files, then the playgrounds. */
export const WORLD_CHOICES: readonly WorldChoice[] = [
  ...choicesOf(
    Object.values(
      import.meta.glob<WorldFile>('../../../shared/worldgen/worlds/*.json', {
        eager: true,
        import: 'default',
      }),
    ),
  ),
  ...sceneChoicesOf(Object.values(SCENES) as SceneFile[]),
];

/** `name` when it is one of `choices` (a route's `worldgen`), else '' (the build's terrain). */
export function worldChoice(name: string, choices: readonly WorldChoice[] = WORLD_CHOICES): string {
  return choices.some((c) => c.name === name) ? name : '';
}
