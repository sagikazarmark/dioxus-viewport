# WebGL2 renderer comparison

The three-d reference reduced the demo's gzip size by **74%** and started
sooner in both local runs. Keep wgpu as the default: it also supports WebGPU,
native rendering, instancing and a bounded mesh history. The selection
results are too variable to establish a latency advantage.

## Release demo, Linux x86_64, 2026-12-21

Both bundles used the same Dioxus 0.7.10 demo, Rust 1.100.1, Chromium
157.0.8103.78, SwiftShader WebGL2 and a 1280 × 840 page. The default
bundle includes WebGPU and WebGL2; the harness hides `navigator.gpu`.
The experimental build includes only WebGL2. These are whole-demo sizes
including HTML, JS and Wasm, each compressed separately at gzip level 9.

| Build | Raw bytes | Gzip bytes | Wasm capacity after orbit |
|---|---:|---:|---:|
| wgpu 26.0.1 | 2,504,219 | 934,227 | 27.1–27.2 MiB |
| three-d 0.19.0 | 596,096 | 240,023 | 17.2 MiB |

Wasm capacity is `memory.buffer.byteLength`. It includes spare capacity
and excludes GPU allocations, the browser heap and process overhead.

| Run order | Build | Startup median | Selection median / p95 | Orbit interval median / p95 |
|---|---|---:|---:|---:|
| A, first | three-d | 186.5 | 52.1 / 106.6 | 33.3 / 38.4 |
| A, second | wgpu | 282.1 | 56.3 / 62.9 | 33.3 / 43.5 |
| B, first | wgpu | 306.6 | 56.0 / 63.6 | 33.3 / 46.3 |
| B, second | three-d | 194.5 | 51.9 / 58.4 | 33.3 / 38.2 |

All times are milliseconds. These measurements cover CPU-side WebGL calls
on a software renderer. They cannot establish GPU completion or display
timing on physical devices.

- Startup: navigation to the first indexed draw on all three sample
  canvases, five reloads per run, uncompressed files served on localhost.
- Selection: a generated 168 × 168 binary STL grid, two copies, 112,896
  triangles per view. Alternate copies from the top view. Time pointer
  release to the end of the main canvas's next indexed draw callback.
  Discard one warm-up; verify the selected copy on each of 20 clicks.
- Orbit: 90 pointer moves scheduled once per animation frame produced
  44 intervals between main-view draw callbacks in each run. Both paths
  made zero additional vertex/index buffer uploads during selection and orbit.
- Cleanup: the browser tour forces context loss on a live canvas, verifies
  the error, then remounts all three views six times. It checks that each
  old WebGL context is lost and each replacement renders.
  This checks context lifetime, not long-term memory growth.

## Reproduce

These historical measurements predate the gallery. The isolated three-d
viewer and the component both accept `--no-default-features --features three-d`.
The current orbit driver repeats the original 90-move path forward and
backward four times during one capture. It records all 720 scheduled input
timestamps and draw submissions, and requires at least 300 intervals ending
within demand, with capture held throughout. The driver reports a hold for
an active p95 above 33 ms or a gap above 150 ms. `just compare` still runs
both builds and propagates failures. Retain the raw series. A difference
between counts alone cannot identify which poses reached the display.

Run `just compare` in the workspace shell. It builds both demos and runs
order B. To repeat order A against those bundles:

```bash
node tests/browser.mjs demo/target/three-d/public three-d measure
node tests/browser.mjs demo/target/wgpu/public wgpu measure
```

The [measurement script](tests/measure.mjs) instruments WebGL calls for
comparison and qualification. The functional GL tours also temporarily
count draws in their input-order checks. They compare the projected axes
after each burst and after a two-tick drain. For a visible window, set
`HEADED=1` on each command and keep the window focused. Use a process
timeout (for example `timeout 180 node ...`) and retain failed runs.
Virtual displays are useful for window-mode checks only.
