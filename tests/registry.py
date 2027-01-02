"""Rehearse release offline against Cargo's staged index and real archives.

Run after just package-archives. Copy the locked third-party artifacts to a local
registry; use a new Cargo home with no credentials, config or source cache.
"""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import tomllib

if not __debug__:
    raise SystemExit("registry checks require Python assertions")

root = Path.cwd()
stage = Path(tempfile.mkdtemp(prefix="viewport-registry-")).resolve()
assert not stage.is_relative_to(root)
print("Rehearsal:", stage, flush=True)
registry = stage / "registry"
client = stage / "consumer"
(client / "src").mkdir(parents=True)
pkg = Path(json.loads(subprocess.check_output(
    ["cargo", "metadata", "--locked", "--format-version", "1", "--no-deps"]
))["target_directory"]) / "package"
cache = Path(os.environ.get("CARGO_HOME", Path.home()/".cargo")) / "registry"
# Keep devenv's target linker (Clang on Linux) when isolating Cargo's registry.
env = {
    k: v for k, v in os.environ.items()
    if not k.startswith("CARGO_") or (k.startswith("CARGO_TARGET_") and k.endswith("_LINKER"))
}
env.update(CARGO_HOME=str(stage/"cargo"), CARGO_NET_OFFLINE="true",
           CARGO_PROFILE_DEV_DEBUG="0", CARGO_INCREMENTAL="0", CARGO_BUILD_JOBS="4")
# The isolated consumer must use the same toolchain as the workspace.
channel = os.environ.get("RUSTUP_TOOLCHAIN")
for tool in ("rustc","cargo"):
    expected=subprocess.check_output([tool,"-Vv"],cwd=root,text=True)
    actual=subprocess.check_output([tool,"-Vv"],cwd=client,env=env,text=True)
    print("Consumer:",actual,flush=True)
    if expected!=actual:
        raise RuntimeError(f"consumer {tool} differs from workspace: expected {expected}")
    if tool=="rustc" and channel:
        if channel.replace(".","").isdigit():
            if f"release: {channel}" not in actual.splitlines():
                raise RuntimeError(f"expected Rust {channel}; check the selected PATH")
        else:
            selected=subprocess.check_output(["rustup","run",channel,tool,"-Vv"],text=True)
            if actual!=selected:
                raise RuntimeError(f"rustc does not match rustup channel {channel}")
wasm = "wasm32-unknown-unknown"
names = ["dioxus-viewport-core", "dioxus-viewport-wgpu", "dioxus-viewport-three-d", "dioxus-viewport"]
version = tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]

def relative(name):
    prefix = (str(len(name)) if len(name) <= 2 else "3/"+name[0]
              if len(name) == 3 else name[:2]+"/"+name[2:4])
    return Path(prefix)/name

def install(src, record):
    data = json.loads(record)
    name = data["name"]
    assert hashlib.sha256(src.read_bytes()).hexdigest() == data["cksum"]
    index = registry/"index"/relative(name)
    index.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src, registry/src.name)
    with index.open("ab") as f:
        f.write(record.strip()+b"\n")

# Explicit local-registry replacement for the entire crates.io source.
# No path dependencies or patches. Limit available versions to this snapshot.
for dep in tomllib.loads(Path("Cargo.lock").read_text())["package"]:
    if "source" not in dep:
        continue
    name, v = dep["name"], dep["version"]
    src = next((cache/"cache").glob(f"index.crates.io-*/{name}-{v}.crate"))
    idx = cache/"index"/src.parent.name/".cache"/relative(name)
    records = idx.read_bytes().split(b"\0")
    record = records[records.index(v.encode())+1]
    assert json.loads(record)["cksum"] == dep["checksum"]
    install(src, record)

def cargo(*args, fail=False):
    cmd = ["cargo", "--config", 'source.crates-io.replace-with="rehearsal"',
           "--config", f'source.rehearsal.local-registry={json.dumps(str(registry))}', *args]
    p = subprocess.run(cmd, env=env, cwd=client, capture_output=True, text=True)
    if fail:
        assert p.returncode and f"no matching package named `{names[-1]}`" in p.stderr,p.stderr
        print("Interrupted after renderer: facade resolution rejected")
    elif p.returncode:
        raise RuntimeError(p.stderr)
    return p.stdout

def manifest(n):
    (client/"Cargo.toml").write_text("""[workspace]
resolver = "3"
[package]
name = "viewer"
version = "0.0.0"
edition = "2024"
publish = false
[dependencies]
""" + "\n".join(f'{name} = "={version}"' for name in names[:n]) + "\n")

(client/"src/main.rs").write_text("fn main() {}\n")
for i, name in enumerate(names, 1):
    if i == len(names):
        lock = (client/"Cargo.lock").read_bytes()
        manifest(i)
        cargo("generate-lockfile", fail=True)
        manifest(i-1)
        assert (client/"Cargo.lock").read_bytes() == lock
        cargo("check", "--locked")
    archive = pkg/f"{name}-{version}.crate"
    if "VIEWPORT_ARCHIVES" in os.environ:
        retained = Path(os.environ["VIEWPORT_ARCHIVES"])/archive.name
        assert retained.read_bytes()==archive.read_bytes(),f"wrong archive: {name}"
    install(archive, (pkg/"tmp-registry/index/di/ox"/name).read_bytes())
    staged=hashlib.sha256((registry/archive.name).read_bytes()).hexdigest()
    entry=json.loads((registry/"index"/relative(name)).read_bytes())
    assert (entry["name"],entry["vers"],entry["cksum"])==(name,version,staged)
    print("Staged:",archive.name,staged,flush=True)
    manifest(i)
    cargo("generate-lockfile")
    cargo("check", "--locked")
    print(name, "resolved and checked", flush=True)

manifest_text = (client/"Cargo.toml").read_text().split("[dependencies]")[0]
dependencies = manifest_text+"""[dependencies]
dioxus = { version = "=0.7.10", default-features = false, features = ["minimal", "web"] }
"""
(client/"Cargo.toml").write_text(dependencies+f'dioxus-viewport = "={version}"\n')
(client/"Cargo.lock").unlink()
with tarfile.open(pkg/f"dioxus-viewport-{version}.crate") as archive:
    (client/"src/main.rs").write_bytes(archive.extractfile(
        f"dioxus-viewport-{version}/examples/triangle.rs").read())
cargo("generate-lockfile")
tree = cargo("tree", "--locked", "--target", wasm, "-e", "normal")
assert str(root) not in tree and "three-d" not in tree
assert all(name+" v"+version in tree for name in names if "three-d" not in name)
(stage/"tree.txt").write_text(tree)
for mode in ["triangle", "linked", "three-d"]:
    alternative = mode == "three-d"
    if mode != "triangle":
        (client/"Cargo.lock").unlink()
        features = 'default-features = false, features = ["stl", "three-d"]' if alternative else 'features = ["stl"]'
        (client/"Cargo.toml").write_text(dependencies+
            f'dioxus-viewport = {{ version = "={version}", {features} }}\nglam = "0.30"\n'
            + '[features]\ndefault = ["dioxus/asset"]\ngallery = []\nthree-d = []\n')
        cargo("generate-lockfile")
        (client/"src/examples").mkdir(exist_ok=True)
        for src in ("main.rs","compare.rs","style.css","ring.rs","examples.rs","examples/viewer.rs"):
            shutil.copyfile(root/"demo/src"/src, client/"src"/src)
    (stage/f"{mode}.lock").write_bytes((client/"Cargo.lock").read_bytes())
    tree = cargo("tree", "--locked", "--target", wasm, "-e", "normal")
    (stage/f"{mode}.tree").write_text(tree)
    excluded = "wgpu" if alternative else "three-d"
    assert str(root) not in tree and excluded not in tree
    packages=tomllib.loads((client/"Cargo.lock").read_text())["package"]
    for name in names:
        if excluded in name:
            continue
        assert name+" v"+version in tree
        entry,=[p for p in packages if p["name"]==name]
        assert entry["source"].startswith("registry+")
        assert entry["checksum"]==hashlib.sha256((pkg/f"{name}-{version}.crate").read_bytes()).hexdigest()
    assert not any(excluded in p["name"] for p in packages)
    cargo("build", "--locked", "--release", "--target", wasm, *(["--features","three-d"] if alternative else []))
    public = stage / mode
    subprocess.run(["wasm-bindgen", "--target", "web", "--out-dir", public,
                    client/"target"/wasm/"release/viewer.wasm"], check=True, env=env)
    # This standalone consumer runs wasm-bindgen directly, without dx's asset bundler.
    stylesheet = ""
    if mode != "triangle":
        shutil.copyfile(client/"src/style.css", public/"style.css")
        stylesheet = '<link rel="stylesheet" href="style.css">'
    (public/"index.html").write_text('<!doctype html><meta charset="utf-8">'+stylesheet+"""<div id="main"></div>
<script type="module">import init from './viewer.js';await init();</script>""")
    subprocess.run(["node", "tests/browser.mjs", public, mode], check=True, env=env)
