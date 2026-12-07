struct Params {
  resolution: vec2f,
  time: f32,
  intro: f32,
  pixelRatio: f32,
  aspect: f32,
  columns: f32,
  rows: f32,
  // 1 to mark threats on the terrain, each with a pulsing ring and a beacon above it.
  threats: f32,
}

@group(0) @binding(0) var<uniform> params: Params;

const WIDTH = 34.0;
const DEPTH = 34.0;
const NEAR = 0.6;
const SPEED = 0.55;
const CAMERA_Y = 2.6;
const PITCH = 0.2;
const FOCAL = 1.6;
const RED = vec3f(0.961, 0.188, 0.012);
const EMBER = vec3f(0.55, 0.09, 0.03);
const ASH = vec3f(0.42, 0.38, 0.36);

// Threats sit at most one to a band of ground this deep, anywhere across it.
const SPACING = 4.5;
// The bands in view at once, and the instances in each one's beacon: its line, the radar at its
// top, and the blinking dot in the radar's middle. The renderer draws SLOTS × BEACON instances
// after the terrain's.
const SLOTS = 9u;
const BEACON = 3u;
const BEACON_HEIGHT = 2.6;
const TAU = 6.28318530718;

fn hash(p: vec2f) -> f32 {
  return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453);
}

fn noise(p: vec2f) -> f32 {
  let i = floor(p);
  let f = fract(p);
  let u = f * f * (3.0 - 2.0 * f);
  return mix(
    mix(hash(i), hash(i + vec2f(1.0, 0.0)), u.x),
    mix(hash(i + vec2f(0.0, 1.0)), hash(i + vec2f(1.0, 1.0)), u.x),
    u.y,
  );
}

// Ridged fractal noise: sharp crests, soft valleys.
fn ridges(p: vec2f) -> f32 {
  var sum = 0.0;
  var amplitude = 0.5;
  var q = p;
  for (var i = 0; i < 4; i++) {
    let n = 1.0 - abs(noise(q) * 2.0 - 1.0);
    sum += n * n * amplitude;
    q = q * 2.03 + vec2f(17.0, 9.0);
    amplitude *= 0.5;
  }
  return sum;
}

// The terrain's height at a point on the ground, low in the middle so the card sits in a valley,
// with mountains toward the sides.
fn height(ground: vec2f) -> f32 {
  let sides = smoothstep(1.5, 13.0, abs(ground.x));
  return ridges(ground * 0.16) * (0.7 + sides * 4.6) + sides * 1.6;
}

// A random number from 0 to 1 for a band of ground, different for each `salt`. An integer hash,
// since `hash`'s large `sin` arguments lose precision on some GPUs and stop looking random.
fn random(band: f32, salt: u32) -> f32 {
  var state = (bitcast<u32>(i32(band)) ^ (salt * 2654435769u)) * 747796405u + 2891336453u;
  state = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
  return f32((state >> 22u) ^ state) / 4294967295.0;
}

// The threat in a band of ground, if it has one: its spot on the ground, and 1 or 0.
fn threat(band: f32) -> vec3f {
  let x = (random(band, 1u) - 0.5) * WIDTH * 0.85;
  let z = (band + 0.2 + random(band, 2u) * 0.6) * SPACING;
  return vec3f(x, z, step(0.35, random(band, 3u)));
}

// How far a threat's beacon is through its ping, which each threat repeats on its own random
// schedule: seconds since it last fired, how far up its line has shot (0 to 1), and how visible it
// still is (fading out after a few seconds).
fn ping(band: f32) -> vec3f {
  let period = mix(4.0, 9.0, random(band, 4u));
  let since = fract(params.time / period + random(band, 5u)) * period;
  return vec3f(since, smoothstep(0.0, 0.45, since), 1.0 - smoothstep(2.6, 3.6, since));
}

struct VertexOut {
  @builtin(position) position: vec4f,
  @location(0) local: vec2f,
  @location(1) color: vec3f,
  @location(2) alpha: f32,
  // 1 for a radar, which the fragment draws from `local`, its sweep's angle, and its ping's phase.
  @location(3) radar: f32,
  @location(4) sweep: f32,
  @location(5) ping: f32,
}

// Where a point in front of the camera lands on screen, and how far away it is. The camera is at
// (0, CAMERA_Y, 0), looking down +z and pitched toward the ground.
fn project(x: f32, y: f32, z: f32) -> vec3f {
  let relative = vec3f(x, y - CAMERA_Y, z);
  let depth = relative.z * cos(PITCH) - relative.y * sin(PITCH);
  let up = relative.y * cos(PITCH) + relative.z * sin(PITCH);
  return vec3f(vec2f(relative.x * FOCAL / params.aspect, up * FOCAL) / depth, depth);
}

fn fade(z: f32) -> f32 {
  return (1.0 - smoothstep(DEPTH * 0.45, DEPTH, z)) * smoothstep(NEAR + 1.0, NEAR + 9.0, z);
}

fn place(corner: vec2f, at: vec3f, size: f32) -> vec4f {
  if (at.z <= 0.1) {
    return vec4f(2.0, 2.0, 0.0, 1.0);
  }
  return vec4f(at.xy + corner * size * params.pixelRatio / params.resolution, 0.0, 1.0);
}

@vertex fn vs_main(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32) -> VertexOut {
  var quad = array<vec2f, 6>(
    vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(-1.0, 1.0),
    vec2f(-1.0, 1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0),
  );
  let corner = quad[vertex];
  let travel = params.time * SPEED;
  let grid = u32(params.columns) * u32(params.rows);

  var out: VertexOut;
  out.local = corner;

  if (instance >= grid) {
    return beacon(instance - grid, corner, travel);
  }

  let column = f32(instance % u32(params.columns));
  let row = f32(instance / u32(params.columns));
  let jitter = vec2f(hash(vec2f(column, row)), hash(vec2f(row, column))) - 0.5;

  let x = ((column + jitter.x) / params.columns - 0.5) * WIDTH;
  let z = fract(((row + jitter.y) / params.rows * DEPTH - travel) / DEPTH) * DEPTH + NEAR;
  let ground = vec2f(x, z + travel);

  let crest = ridges(ground * 0.16);
  let y = height(ground) * params.intro;

  // How close the dot is to a threat, which glows where its beacon rises.
  var marked = 0.0;
  if (params.threats > 0.0) {
    let band = floor(ground.y / SPACING);
    for (var d = -1.0; d <= 1.0; d += 1.0) {
      let found = threat(band + d);
      if (found.z == 0.0) {
        continue;
      }
      let lit = 0.35 + 0.65 * ping(band + d).z;
      marked = max(marked, (1.0 - smoothstep(0.25, 0.9, length(ground - found.xy))) * lit);
    }
  }

  let peak = clamp(crest * 1.25, 0.0, 1.0);
  let at = project(x, y, z);

  out.color = mix(mix(EMBER, RED, smoothstep(0.2, 0.7, peak)), RED, marked);
  out.alpha = fade(z) * max(0.45 + peak * 0.55, marked) * params.intro;
  out.position = place(corner, at, clamp(11.0 / at.z, 0.9, 3.6) * (1.0 + marked * 0.6));
  return out;
}

// A beacon over a threat: a straight line that shoots up from it when it pings, to a radar turning
// around a blinking dot.
fn beacon(index: u32, corner: vec2f, travel: f32) -> VertexOut {
  var out: VertexOut;

  let slot = f32(index / BEACON);
  let part = index % BEACON;
  let band = floor((travel + NEAR) / SPACING) + slot;
  let found = threat(band);
  let z = found.y - travel;

  if (params.threats == 0.0 || found.z == 0.0 || z < NEAR || z > NEAR + DEPTH) {
    out.position = vec4f(2.0, 2.0, 0.0, 1.0);
    return out;
  }

  let fired = ping(band);
  let ground = height(found.xy) * params.intro;
  let tall = BEACON_HEIGHT * fired.y * smoothstep(0.0, 1.0, params.intro);
  let base = project(found.x, ground + 0.2, z);
  // Perspective would lean the top away from the middle of the screen. Keeping it right above the
  // base makes the beacon stand straight.
  let raised = project(found.x, ground + 0.2 + tall, z);
  let top = vec3f(base.x, raised.y, raised.z);
  let visible = fade(z) * params.intro * fired.z;
  // The radar and its dot show up once the line reaches the top.
  let arrived = smoothstep(0.35, 0.55, fired.x);

  if (part == 1u) {
    let seed = random(band, 6u);
    out.local = corner;
    out.color = RED;
    out.alpha = visible * arrived;
    out.radar = 1.0;
    out.sweep = fract(params.time * 0.35 + seed);
    out.ping = fract(max(fired.x - 0.45, 0.0) / 1.4);
    out.position = place(corner, top, clamp(130.0 / top.z, 18.0, 90.0));
    return out;
  }

  if (part == 2u) {
    let blink = 0.55 + 0.45 * sin(params.time * 4.0 + band * 1.7);
    out.local = corner;
    out.color = RED;
    out.alpha = visible * arrived * blink;
    out.position = place(corner, top, clamp(11.0 / top.z, 0.9, 3.6) * 2.4);
    return out;
  }

  // A thin quad from base to top, the same color and width all the way up. `local` keeps the
  // fragment's dot mask from cutting it into a circle.
  let along = corner.y * 0.5 + 0.5;
  let width = 1.2 * params.pixelRatio;
  let at = vec2f(base.x + corner.x * width / params.resolution.x, mix(base.y, top.y, along));
  out.local = vec2f(corner.x * 0.5, 0.0);
  out.color = RED;
  out.alpha = visible * 0.85;
  out.position = vec4f(at, 0.0, 1.0);
  return out;
}

@fragment fn fs_main(in: VertexOut) -> @location(0) vec4f {
  let r = length(in.local);
  var alpha = (1.0 - smoothstep(0.55, 1.0, r)) * in.alpha;
  if (in.radar > 0.5) {
    alpha = radar(in.local, r, in.sweep, in.ping) * in.alpha;
  }
  return vec4f(in.color * alpha, alpha);
}

// A radar screen across a quad's `local` square: range rings, a sweep with a fading trail drawn in
// dots, and a ping pulsing out to the edge.
fn radar(local: vec2f, r: f32, sweep: f32, ping: f32) -> f32 {
  if (r > 1.0) {
    return 0.0;
  }
  var rings = 0.0;
  for (var ring = 1.0; ring <= 3.0; ring += 1.0) {
    rings = max(rings, 1.0 - smoothstep(0.0, 0.035, abs(r - ring / 3.0)));
  }
  let cell = fract(local * 9.0) - 0.5;
  let grain = 1.0 - smoothstep(0.12, 0.24, length(cell));
  let bearing = fract(atan2(local.y, local.x) / TAU + 1.0);
  let trail = exp(-fract(sweep - bearing) * 7.0) * grain;
  let pulse = (1.0 - smoothstep(0.0, 0.05, abs(r - ping))) * (1.0 - ping);
  return max(max(rings * 0.4, trail * 0.8), pulse * 0.9);
}
