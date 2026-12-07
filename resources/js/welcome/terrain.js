import { clock, draw, frameLoop, init, surface } from 'vgpu';

import shader from './terrain.wgsl';

const COLUMNS = 560;
const ROWS = 320;
const INTRO_SECONDS = 2.4;
// The beacons over threats, a line, a radar, and a dot each: SLOTS × BEACON in terrain.wgsl.
const BEACON_INSTANCES = 9 * 3;

/** Draw the dot terrain. With `threats`, some dots are marked as threats, each with a beacon. */
export async function renderTerrain(canvas, { threats = false } = {}) {
  const gpu = await init();
  const output = surface(gpu, canvas, { dpr: [1, 2], clearColor: [0, 0, 0, 0] });

  const terrain = draw(gpu, {
    shader,
    vertices: 6,
    instances: COLUMNS * ROWS + (threats ? BEACON_INSTANCES : 0),
    blend: { color: { src: 'one', dst: 'one-minus-src-alpha' }, alpha: { src: 'one', dst: 'one-minus-src-alpha' } },
  });

  await terrain.compile(output);

  const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  const time = clock(gpu);

  frameLoop(gpu, (frame) => {
    terrain.set({
      params: {
        resolution: output.size,
        time: reducedMotion ? 0 : time.time,
        intro: reducedMotion ? 1 : 1 - (1 - Math.min(1, time.time / INTRO_SECONDS)) ** 3,
        pixelRatio: output.dpr,
        aspect: output.size[0] / output.size[1],
        columns: COLUMNS,
        rows: ROWS,
        threats: threats ? 1 : 0,
      },
    });
    frame.pass(output, terrain);
  });

  return () => gpu.dispose();
}
