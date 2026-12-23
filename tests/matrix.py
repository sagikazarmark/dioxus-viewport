"""Exercise feature powersets independently so Cargo cannot unify them."""
from itertools import combinations
import subprocess

wasm = "wasm32-unknown-unknown"
subprocess.run(["rustc","-Vv"],check=True)
for package,features in (("dioxus-viewport-core",["stl","wire"]),
                         ("dioxus-viewport-wgpu",["webgpu","webgl"]),
                         ("dioxus-viewport-three-d",[]),
                         ("dioxus-viewport",["webgpu","webgl","three-d","stl"])):
    for k in range(len(features)+1):
        for combo in combinations(features,k):
            for target in ("host-tuple",wasm):
                args = ["cargo","check","--locked","--lib","-p",package,"--target",target,
                        "--no-default-features","--features",",".join(combo)]
                print(*args,flush=True)
                result = subprocess.run(args,capture_output=True,text=True)
                if target==wasm and "webgpu" in features and not {"webgl","webgpu","three-d"}.intersection(combo):
                    if not result.returncode or "enable webgpu or webgl" not in result.stderr:
                        raise SystemExit(f"missing backend diagnostic: {result.stderr}")
                elif result.returncode:
                    raise SystemExit(result.stderr)
for target in ("host-tuple",wasm):
    subprocess.run(["cargo","check","--workspace","--locked","--target",target,
                    "--all-features","--examples"],check=True)
    subprocess.run(["cargo","doc","--workspace","--locked","--no-deps","--target",target],check=True)
for features in ([],["--no-default-features","--features","three-d"],["--no-default-features","--features","wgpu"]):
    subprocess.run(["cargo","check","--manifest-path","demo/Cargo.toml",
                    "--locked","--target",wasm,*features],check=True)
