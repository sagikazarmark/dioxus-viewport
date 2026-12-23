"""Collect license evidence from locked dependencies for private rights review."""
from pathlib import Path
import hashlib
import json
import subprocess
import sys

out = Path(sys.argv[1]).resolve()
out.mkdir()
packages = {}
for manifest in ["Cargo.toml","demo/Cargo.toml"]:
    graph=json.loads(subprocess.check_output(["cargo","metadata","--locked",
        "--manifest-path",manifest,"--format-version","1","--all-features"]))
    for package in graph["packages"]:
        packages[package["id"]]=package
records=[]
for package in sorted(packages.values(),key=lambda p:(p["name"],p["version"])):
    root=Path(package["manifest_path"]).parent
    files=[f for f in root.iterdir() if f.name.lower().startswith(
        ("license","licence","copying","copyright","notice","unlicense"))]
    if package["license_file"]:
        files.append(root/package["license_file"])
    texts={}
    for path in files:
        if not path.is_file() or not path.resolve().is_relative_to(root.resolve()):
            continue
        data=path.read_bytes()
        digest=hashlib.sha256(data).hexdigest()
        texts[path.name]=digest
        (out/digest).write_bytes(data)
    records.append(dict(package=package["name"],version=package["version"],
        license=package["license"],source=package["source"] or "workspace",texts=texts))
(out/"inventory.json").write_text(json.dumps(records,indent=2))
print(len(records),"Cargo records across release, dev, platform and demo graphs")
print("Requires manual sourcing:",[p["package"] for p in records if not p["texts"]])
print("Review generated glue, bundled third-party code, npm and inherited rights separately.")
