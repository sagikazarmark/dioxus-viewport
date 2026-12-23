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
[Deploy](../.github/workflows/deploy.yaml) runs independently. When enabled,
it builds and tests its own bundle without deployment credentials. The
protected upload job downloads those static files and authenticates via STS.

[`cloudflare.config.ts`](cloudflare.config.ts) configures the static-assets
Worker `dioxus-viewport-demo` on workers.dev. SPA fallback handles direct
visits to the example routes. [`wrangler.config.ts`](wrangler.config.ts)
points local Wrangler at `dist/public`. The deploy recipes pass that directory
explicitly to `cf` so only the tested site is packaged. Both CLIs are
installed from the demo's npm lockfile.

An authorized owner can upload the tested files with
`ENABLE_DEPLOYMENT=yes just demo deploy` using an authenticated `cf`
session. Keep the previous bundle for rollback.

Uploads are off by default. To enable them, protect the relevant GitHub
environments, restrict Cloudflare STS to the repository's `ci.deploy` scope,
and set `CLOUDFLARE_STS_URL`. Set the following switches independently as
repository variables so the build job can read them:

- `ENABLE_DEPLOYMENT=yes` enables production on pushes to `main` through
  the `production` environment.
- `ENABLE_PREVIEWS=yes` enables `just demo preview <pr>` for
  same-repository pull requests opened by people through the `preview`
  environment. Require reviewer approval before issuing credentials.
  Deploy uses the base branch's tooling and Cloudflare configuration,
  deploys a named preview `pr-<number>` and comments with the preview URLs.

The local Wrangler process never uploads the bundle.
