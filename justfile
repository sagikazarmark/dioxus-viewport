set lazy
set default-list
set ignore-comments

# The demo app: `just demo <recipe>`, or `just <recipe>` in demo/.
mod demo

# Run the local CI jobs, including the demo, without deploying.
ci: ci-lib demo::ci

# The renderer tests use isolated viewers to exercise the library.
ci-lib: check-workflows fmt clippy test (bench "--test") (fuzz "stl" "-runs=10000") package doc build build-wasm test-features independence audit deny test-browser browser browser-webgpu browser-three-d
    # Reuse the isolated viewer built by `browser`.
    if [ "{{os()}}" = linux ]; then just --no-deps test-vulkan firefox-software; fi

alias check := ci

# Check formatting.
fmt:
    cargo fmt --all --check
    cargo fmt --manifest-path fuzz/Cargo.toml --check

clippy:
    cargo clippy --workspace --locked --all-targets --all-features -- -D warnings
    cargo clippy --workspace --locked --target wasm32-unknown-unknown --all-features --lib -- -D warnings

test: test-traces
    cargo test --locked -p dioxus-viewport-core
    cargo test --locked --workspace --all-features

test-traces:
    python3 -B tests/trace_test.py

# Run native core benchmarks, optionally filtered by name.
[positional-arguments]
bench *args:
    cargo bench --locked -p dioxus-viewport-core --all-features --bench viewport -- "$@"

# Coverage-guided fuzzing on stable Rust. Pass libFuzzer options after the target.
[positional-arguments]
fuzz target="stl" *args:
    shift && cargo fuzz run --sanitizer none {{quote(target)}} -- "$@"

# Verify the publishable crates without uploading.
package:
    cargo publish --dry-run --workspace --locked

# Audit Cargo.lock for vulnerable crates.
audit:
    cargo audit

# Check advisories, licenses, dependency bans and sources.
deny:
    cargo deny --workspace --all-features --locked check

# Exercise the Dioxus component lifecycle in headless Firefox.
test-browser:
    CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER="$(command -v wasm-bindgen-test-runner)" \
    GECKODRIVER="$(command -v geckodriver)" \
    cargo test --locked --target wasm32-unknown-unknown -p dioxus-viewport --test browser

[env("RUSTDOCFLAGS", "-D warnings")]
doc:
    cargo doc --locked --workspace --all-features --no-deps
    cargo doc --locked --workspace --all-features --target wasm32-unknown-unknown --no-deps

build:
    cargo build --locked --workspace
    cargo build --locked -p dioxus-viewport-wgpu --no-default-features

build-wasm:
    cargo build --locked -p dioxus-viewport-core --target wasm32-unknown-unknown
    cargo build --locked -p dioxus-viewport --example triangle --target wasm32-unknown-unknown

test-features: demo::build-assets
    RUSTDOCFLAGS="-D warnings" python3 tests/matrix.py

qualify mode trace: demo::viewer-build browser-deps
    QUALIFY={{quote(mode)}} TRACE={{quote(trace)}} node tests/browser.mjs
    QUALIFY={{quote(mode)}} python3 tests/trace.py {{quote(trace)}}

verify-trace trace:
    python3 tests/trace.py {{quote(trace)}}

attended: demo::viewer-build
    python3 tests/attended.py serve

blank-card:
    python3 tests/attended.py blank

verify-card card trace revision:
    python3 tests/attended.py check {{quote(card)}} {{quote(trace)}} {{quote(revision)}}

notices directory:
    python3 tests/notices.py {{quote(directory)}}

firefox: demo::viewer-build
    FIREFOX="${FIREFOX:-$(command -v firefox)}" python3 tests/attended.py firefox

# Test Firefox WebGL2 on a virtual display without a physical GPU.
[linux]
firefox-software: demo::viewer-build
    FIREFOX="${FIREFOX:-$(command -v firefox)}" MOZ_ENABLE_WAYLAND=0 LIBGL_ALWAYS_SOFTWARE=1 \
    __EGL_VENDOR_LIBRARY_FILENAMES="$VIEWPORT_MESA/share/glvnd/egl_vendor.d/50_mesa.json" \
    LD_LIBRARY_PATH="$VIEWPORT_MESA/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" \
    timeout 90 xvfb-run --auto-display -s '-screen 0 1280x960x24' python3 tests/attended.py firefox

scale:
    cargo run --release --locked -p dioxus-viewport-core --features wire --example scale

occlusion:
    cargo run --release --locked -p dioxus-viewport-core --example occlusion

independence:
    python3 tests/independence.py

[private]
browser-deps:
    npm ci --ignore-scripts --no-audit --no-fund

browser: demo::viewer-build browser-deps
    node tests/browser.mjs

# Exercise WebGPU, device loss and fallback to WebGL2.
browser-webgpu: demo::viewer-build browser-deps
    WEBGPU=1 node tests/browser.mjs

browser-three-d: demo::three-d browser-deps
    node tests/browser.mjs demo/target/three-d/public three-d

compare: demo::viewer-build demo::three-d browser-deps
    #!/usr/bin/env bash
    failed=0
    node tests/browser.mjs demo/target/wgpu/public wgpu measure || failed=1
    node tests/browser.mjs demo/target/three-d/public three-d measure || failed=1
    exit "$failed"

# Keep the archives and temporary registry for offline installation tests.
package-archives:
    cargo package --locked --workspace --list
    cargo package --locked --workspace
    python3 tests/packages.py

test-platform:
    cargo test --locked --release -p dioxus-viewport-wgpu --features wgpu/vulkan --lib -- --ignored --nocapture --test-threads=1

# Run the pixel assertions separately from the hardware microbenchmark.
[linux]
test-vulkan:
    VK_DRIVER_FILES="$VIEWPORT_MESA/share/vulkan/icd.d/lvp_icd.$(uname -m).json" \
    cargo test --locked -p dioxus-viewport-wgpu --features wgpu/vulkan --lib -- --ignored --exact tests::pixels --nocapture

rehearse: package-archives browser-deps
    python3 tests/registry.py

# Validate GitHub Actions workflows.
check-workflows:
    actionlint .github/workflows/*.yaml

# Test with a temporary devenv process manager, or reuse the running stack.
e2e-lightpanda:
    #!/usr/bin/env bash
    set -euo pipefail
    if ! devenv processes list >/dev/null 2>&1; then
        devenv up -d demo:serve lightpanda
        trap 'devenv down' EXIT
    fi
    devenv processes wait --timeout 600
    devenv shell -- just smoke-browser

# Run inside the development shell with the app and Lightpanda running.
smoke-browser:
    test -f demo/node_modules/@playwright/test/package.json || npm ci --prefix demo --ignore-scripts --no-audit --no-fund
    node demo/e2e/lightpanda.mjs
