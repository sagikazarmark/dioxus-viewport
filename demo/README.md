# Dioxus Viewport demo

**Inspect a 3D assembly from several angles with [Dioxus Viewport](../README.md).**

Use a browser with WebGPU or WebGL2. The three-d comparison needs WebGL2.

[Live demo](https://dioxus-viewport-demo.dioxus.cc/) · [Project](../README.md) · [Documentation](../README.md#documentation)

[![A hub surrounded by eight collars, with controls for separating the parts and showing edges](../docs/images/preview.png)](https://dioxus-viewport-demo.dioxus.cc/)

## Try it

1. Open the [assembly](https://dioxus-viewport-demo.dioxus.cc/). Drag to orbit and scroll to zoom.
2. Click **Explode** to separate the parts, then select a face.
3. Switch to **Source** and back to **Demo**. The scene keeps your changes.
4. Open [Linked views](https://dioxus-viewport-demo.dioxus.cc/linked) and select a part in one view. Look for the same selection in the other two.

## Examples

| Example | What to try | Source |
|---|---|---|
| [First triangle](https://dioxus-viewport-demo.dioxus.cc/triangle) | Select a face in a top view | [Triangle](src/examples/triangle.rs) |
| [Assembly](https://dioxus-viewport-demo.dioxus.cc/) | Move several instances of one mesh | [Assembly](src/examples/assembly.rs) |
| [Linked views](https://dioxus-viewport-demo.dioxus.cc/linked) | Share selection across three independent cameras | [Viewer](src/examples/viewer.rs) |
| [Inspection tools](https://dioxus-viewport-demo.dioxus.cc/tools) | Measure between surface hits or isolate a part | [Viewer](src/examples/viewer.rs) |
| [wgpu vs three-d](https://dioxus-viewport-demo.dioxus.cc/renderers) | Compare two renderers with the same camera and selection | [Renderers](src/examples/renderers.rs) |
| [Lighting and antialiasing](https://dioxus-viewport-demo.dioxus.cc/appearance) | Compare wgpu settings, memory and CPU submission time | [Appearance](src/compare.rs) |
| [STL playground](https://dioxus-viewport-demo.dioxus.cc/playground) | Load a binary STL up to 4 MiB and move two copies independently | [Viewer](src/examples/viewer.rs) |

STL files stay in the browser tab.

## Run locally

Install [devenv](https://devenv.sh/getting-started/) and run this from the
repository root:

```bash
devenv up demo:serve
```

Open <http://127.0.0.1:8080> to see the assembly. If the port is busy, run
`devenv processes list` in another terminal to find the allocated port.

In the devenv shell, use `just demo e2e` or `just demo screenshots` against
that server. Run `just demo dry-run` then `just demo e2e-production` to
build, validate and test the release bundle in local Wrangler as CI does.

## Further reading

- [Draw your first triangle](../README.md#quick-start)
- [Work with scenes](../README.md#working-with-scenes)

## Acknowledgements

The layout adapts [Schemaform](https://github.com/sagikazarmark/schemaform)
and [Dioform](https://github.com/sagikazarmark/dioform). The gallery includes
the [Tailwind CSS and daisyUI license notices](https://dioxus-viewport-demo.dioxus.cc/css-licenses.txt).
