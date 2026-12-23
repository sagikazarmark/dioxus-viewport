# Dioxus Viewport demo

**Try [Dioxus Viewport](../README.md) in the [live gallery](https://dioxus-viewport-demo.dioxus.cc/) and see the Rust code behind each view.**

Use a browser with WebGPU or WebGL2. The three-d comparison needs WebGL2.
Drag to orbit, scroll to zoom, or click a face to select it. Switch between
**Demo** and **Source** without losing the scene. The triangle shows both
panes together.

## Quick start

To run the gallery locally, install [devenv](https://devenv.sh/getting-started/).
From the repository root, start the Dioxus Web server and stylesheet watcher:

```bash
devenv up demo:serve
```

Open <http://127.0.0.1:8080> and click **Explode** to separate the assembly.
If the port is busy, run `devenv processes list` in another terminal to find
the allocated port. The [demo module](_devenv.nix) also sets
`PLAYWRIGHT_BASE_URL` in `devenv shell` to the gallery address.

## Examples

| Example | Try it | Source |
|---|---|---|
| [First triangle](https://dioxus-viewport-demo.dioxus.cc/triangle) | Select a face in a top view | [Triangle](src/examples/triangle.rs) |
| [Assembly](https://dioxus-viewport-demo.dioxus.cc/) | Move several instances of one mesh | [Assembly](src/examples/assembly.rs) |
| [Linked views](https://dioxus-viewport-demo.dioxus.cc/linked) | Share selection across three independent cameras | [Viewer](src/examples/viewer.rs) |
| [Inspection tools](https://dioxus-viewport-demo.dioxus.cc/tools) | Measure between surface hits or isolate a part | [Viewer](src/examples/viewer.rs) |
| [wgpu vs three-d](https://dioxus-viewport-demo.dioxus.cc/renderers) | Compare two renderers with the same camera and selection | [Renderers](src/examples/renderers.rs) |
| [Lighting and antialiasing](https://dioxus-viewport-demo.dioxus.cc/appearance) | Compare wgpu settings, memory and CPU submission time | [Appearance](src/compare.rs) |
| [STL playground](https://dioxus-viewport-demo.dioxus.cc/playground) | Load a binary STL up to 4 MiB and move two copies independently | [Viewer](src/examples/viewer.rs) |

Files stay in the browser tab. [Routes](src/app.rs) open the same
[pages](src/pages.rs) locally and in the hosted gallery.

## Acknowledgements

The layout adapts [Schemaform](https://github.com/sagikazarmark/schemaform)
and [Dioform](https://github.com/sagikazarmark/dioform). The gallery includes
the [Tailwind CSS and daisyUI license notices](https://dioxus-viewport-demo.dioxus.cc/css-licenses.txt).
