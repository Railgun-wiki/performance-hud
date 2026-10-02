#!/usr/bin/env python3
"""Inspect control metadata, file modes and launchers without installing a deb."""
import io
import sys
import tarfile
from pathlib import Path
from importlib.util import spec_from_file_location, module_from_spec

spec = spec_from_file_location("sysroot", Path(__file__).with_name("prepare-ubuntu-sysroot.py"))
module = module_from_spec(spec)
spec.loader.exec_module(module)
for filename in sys.argv[1:]:
    print(filename)
    for name, data in module.ar_members(Path(filename).read_bytes()):
        if not name.startswith(("control.tar", "data.tar")):
            continue
        with tarfile.open(fileobj=io.BytesIO(data), mode="r:*") as archive:
            for entry in archive:
                if entry.name.endswith("/control") or entry.name == "control":
                    print(archive.extractfile(entry).read().decode())
                elif name.startswith("data.tar"):
                    print(f"{entry.mode:04o} {entry.name}")
                    if entry.name.endswith((".desktop", "/performance-hud-wayland")):
                        print(archive.extractfile(entry).read().decode())
