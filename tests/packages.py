import json
from pathlib import Path
import subprocess
import tarfile
import tomllib
import hashlib

if not __debug__:
    raise SystemExit("package checks require Python assertions")

data = json.loads(subprocess.check_output([
    "cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"
]))
shipping = {p["name"] for p in data["packages"] if p["publish"] != []}
assert shipping == {"dioxus-viewport", "dioxus-viewport-wgpu", "dioxus-viewport-core", "dioxus-viewport-three-d"}
def archive_path(package):
    return Path(data["target_directory"], "package", f'{package["name"]}-{package["version"]}.crate')

checksums = {p["name"]:hashlib.sha256(archive_path(p).read_bytes()).hexdigest()
             for p in data["packages"] if p["name"] in shipping}
for package in data["packages"]:
    name = package["name"]
    if name not in shipping:
        continue
    stem = f'{name}-{package["version"]}'
    path = archive_path(package)
    root = Path(package["manifest_path"]).parent
    expected = {"Cargo.lock","Cargo.toml","Cargo.toml.orig","LICENSE-MIT","LICENSE-APACHE","README.md"}
    for folder in ("src","tests","examples","benches"):
        expected.update(p.relative_to(root).as_posix() for p in (root/folder).rglob("*") if p.is_file())
    if name=="dioxus-viewport":
        expected.add("examples/triangle.rs")
    with tarfile.open(path) as archive:
        files = set()
        for item in archive:
            assert item.isfile() and item.name.startswith(stem + "/")
            file = item.name[len(stem)+1:]
            assert ".." not in Path(file).parts
            assert file in {"Cargo.lock", "Cargo.toml", "Cargo.toml.orig", "LICENSE-APACHE",
                            "LICENSE-MIT", "README.md", ".cargo_vcs_info.json"} or (
                file.startswith(("src/", "tests/", "examples/", "benches/")) and file.endswith((".rs", ".wgsl", ".vert"))
            ), file
            text = archive.extractfile(item).read().decode()
            assert file not in files
            if file not in {"Cargo.lock","Cargo.toml",".cargo_vcs_info.json"}:
                src=Path(package["manifest_path"]).parent/file.removesuffix(".orig")
                assert text.encode()==src.read_bytes(),file
            if file == "Cargo.toml":
                manifest = tomllib.loads(text)
                assert manifest["package"]["name"] == name
                assert manifest["package"]["version"] == package["version"]
                assert manifest["package"]["license"] == "MIT OR Apache-2.0"
                for table in (manifest, *manifest.get("target", {}).values()):
                    for kind in ("dependencies", "dev-dependencies", "build-dependencies"):
                        for dep, spec in table.get(kind, {}).items():
                            assert not {"path", "git"}.intersection(spec), (name, dep)
                            if dep in shipping:
                                assert spec["version"] == package["version"]
            if file == "Cargo.lock":
                siblings = [p for p in tomllib.loads(text)["package"] if p["name"] in shipping-{name}]
                required = {d["name"] for d in package["dependencies"] if d["name"] in shipping}
                assert {p["name"] for p in siblings}==required and len(siblings)==len(required)
                for dep in siblings:
                    assert dep["source"].startswith("registry+") and dep["checksum"]==checksums[dep["name"]]
            assert all(p not in text for p in ("/home/", "/Users/", "/tmp/", "file://")), file
            files.add(file)
        assert files-{".cargo_vcs_info.json"}==expected, (name,expected-files,files-expected)
        if name == "dioxus-viewport-wgpu":
            assert "src/mesh.wgsl" in files
        if name == "dioxus-viewport-three-d":
            assert "src/mesh.vert" in files
        print(stem, len(files), "files verified", path.stat().st_size,
              hashlib.sha256(path.read_bytes()).hexdigest())
