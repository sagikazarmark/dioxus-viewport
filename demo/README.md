# Dioxus Viewport demo

This Dioxus Web gallery pairs each example with its Rust source. The scene,
camera, and STL parser run in the browser. The layout uses Tailwind CSS and
daisyUI and is adapted from [Schemaform](https://github.com/sagikazarmark/schemaform)
and [Dioform](https://github.com/sagikazarmark/dioform).

## Development

Start the Dioxus server and stylesheet watcher from the repository root:

```console
devenv up demo:serve
```

The [demo module](_devenv.nix) builds the stylesheet before starting the
watcher. It allocates a port starting at 8080. Open a second terminal and
run `devenv shell` from the repository root. `PLAYWRIGHT_BASE_URL` contains
the address of the running gallery.

| Command | Result |
| --- | --- |
| `just demo test` | Run native assembly tests and lint all three Web builds |
| `just demo e2e` | Run Playwright and axe against the running gallery |
| `WEBGPU=1 just demo e2e` | Exercise software WebGPU alongside three-d WebGL2 |
| `just demo screenshots` | Capture all routes at three sizes in `demo/build/screenshots` |
| `just demo build` | Bundle the release gallery into `demo/dist/public` |
| `just demo worker-test` | Run Playwright against the existing bundle in local Wrangler |
| `just demo dry-run` | Build and validate the Worker without uploading |

Both browser recipes forward Playwright arguments. For example, run
`just demo e2e --grep 'deep links'` or `just demo screenshots --project mobile`.
The accessibility tests scan every example in light and dark themes.
Reports, including axe violations, traces and videos on failure, go to
`demo/build/playwright`.

## Examples

`/` opens an assembly. `/triangle` shows the minimum mesh setup.
`/linked`, `/tools` and `/playground` use the three-view editor, with the
inspection controls expanded on `/tools`. `/renderers` links wgpu and
three-d in one scene. `/appearance` compares wgpu quality settings.
Switch between **Demo** and **Source** without losing the current scene.
The triangle shows both panes together. `src/app.rs` defines routes,
`src/pages.rs` composes the pages, and `src/examples/` holds the live code.

## Cloudflare Workers

Build and test the production bundle locally:

```console
devenv shell -- just demo build
devenv shell -- just demo worker-test
```

`worker-test` starts `demo:worker` through devenv, waits for Wrangler, and
stops what it started. To browse the same bundle, run `devenv up demo:worker`
from the repository root. The default port is 8787. With the Worker running,
use `DEMO_WORKER=1 just demo screenshots` in a fresh `devenv shell` to
capture the release gallery.

`just demo build` writes `demo/dist/public`, including `_headers` and the
CSS license notices. [CI](../.github/workflows/ci.yaml) tests the demo and
validates the release bundle on pull requests and pushes to `main`.
[Deploy](../.github/workflows/deploy.yaml) builds the demo directly in the
production or preview job, then authenticates via Cloudflare STS.

[`cloudflare.config.ts`](cloudflare.config.ts) configures the static-assets
Worker `dioxus-viewport-demo` on workers.dev. SPA fallback handles direct
visits to the example routes. [`wrangler.config.ts`](wrangler.config.ts)
points local Wrangler at `dist/public`. The deploy recipes pass that directory
explicitly to `cf` so only the static site is packaged. Both CLIs are
installed from the demo's npm lockfile.

Pushes to `main` deploy to the `production` environment. Same-repository
pull requests from non-bot users deploy a named preview `pr-<number>` through
the `preview` environment. The workflow posts the preview URLs on the PR.
Set `CLOUDFLARE_STS_URL` and configure the repository's `ci.deploy` scope.

With an authenticated `cf` session, run `just demo deploy` or
`just demo preview <pr>` after `just demo build`.

The local Wrangler process never uploads the bundle.
