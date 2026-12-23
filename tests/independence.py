"""Verify package roots and normal dependency boundaries on both platforms."""
import json
from pathlib import Path
import subprocess

root = Path.cwd().resolve()
for manifest in ["Cargo.toml", "demo/Cargo.toml"]:
    data = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--format-version", "1", "--manifest-path", manifest
    ]))
    for package in data["packages"]:
        if package["name"] == "dioxus-viewport" and package["source"] is None:
            assert set(package["features"]) == {"default", "webgpu", "webgl", "three-d", "stl"}
        if package["source"] is None:
            path = Path(package["manifest_path"]).resolve()
            assert path.is_relative_to(root), path
            print(path.relative_to(root))
            for dep in package["dependencies"]:
                if "path" in dep:
                    assert Path(dep["path"]).resolve().is_relative_to(root), dep["name"]

def dependencies(target, package, *flags):
    tree = subprocess.check_output([
        "cargo", "tree", "--locked", "-p", package, "-e", "normal", "--target", target,
        "--prefix", "none", "--format", "{p}", *flags
    ], text=True)
    names = {line.split()[0] for line in tree.splitlines()}
    print(target, package, *flags, len(names), "packages")
    return names


core = "dioxus-viewport-core"
wgpu = "dioxus-viewport-wgpu"
three = "dioxus-viewport-three-d"
wasm = "wasm32-unknown-unknown"
for target in ["host-tuple", wasm]:
    for package in [core, wgpu, three]:
        names = dependencies(target, package)
        assert not any(n.startswith("dioxus") and n not in {package, core} for n in names)
        if package == core:
            assert names.isdisjoint({"bincode", "wgpu", "three-d", "web-sys", "wasm-bindgen"})
    for package, manifest in [("dioxus-viewport", "Cargo.toml"), ("demo", "demo/Cargo.toml")]:
        flags = ["--manifest-path", manifest]
        default = dependencies(target, package, *flags,
                               *(["--no-default-features", "--features", "wgpu"] if package=="demo" else []))
        assert default.isdisjoint({"three-d", three})
        if target == wasm:
            assert {"dioxus", "wgpu", wgpu, core} <= default
            both = dependencies(target, package, *flags, "--all-features")
            assert {"wgpu", wgpu, "three-d", three, core} <= both
            reference = dependencies(target, package, "--manifest-path", manifest,
                                     "--no-default-features", "--features", "three-d")
            assert {"dioxus", "three-d", three, core} <= reference
            assert reference.isdisjoint({"wgpu", wgpu})
