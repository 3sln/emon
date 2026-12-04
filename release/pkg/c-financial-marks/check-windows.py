#!/usr/bin/env python3
"""Compile and run the live invoice consumer from extracted MSVC archives."""

import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def require_file(path: Path) -> Path:
    if not path.is_file():
        raise SystemExit(f"missing packaged file: {path}")
    return path


def main() -> None:
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("addon", type=Path, help="extracted C financial add-on directory")
    args.add_argument("core", type=Path, help="extracted C core directory")
    args.add_argument("invoice", type=Path, help="path to Emon's samples/invoice.pdf")
    args.add_argument("--compiler", help="MSVC cl.exe or LLVM clang-cl.exe")
    options = args.parse_args()

    if sys.platform != "win32":
        args.error("the MSVC consumer must run on Windows")
    compiler = shutil.which(options.compiler) if options.compiler else (
        shutil.which("cl.exe") or shutil.which("clang-cl.exe")
    )
    if not compiler:
        raise SystemExit("no MSVC C compiler found; run in a Visual Studio developer environment")

    addon, core, invoice = (p.resolve(strict=True) for p in (options.addon, options.core, options.invoice))
    addon_lib = require_file(addon / "lib" / "emon_financial_marks_c.lib")
    core_lib = require_file(core / "lib" / "emon.dll.lib")
    core_dll = require_file(core / "lib" / "emon.dll")
    link_file = require_file(addon / "lib" / "native-static-libs.txt")
    native_libs = link_file.read_text(encoding="utf-8").split()
    if not native_libs:
        raise SystemExit(f"packaged native link flags are empty: {link_file}")
    require_file(addon / "include" / "emon_financial_marks.h")
    require_file(core / "include" / "emon.h")
    require_file(core / "include" / "emon_adapter.h")
    source = Path(__file__).resolve().parent / "test" / "live.c"

    with tempfile.TemporaryDirectory(prefix="emon-c-marks-msvc-") as work:
        # Windows searches the executable's directory for the imported core DLL.
        shutil.copy2(core_dll, Path(work) / core_dll.name)
        subprocess.run([
            compiler, "/nologo", "/std:c11", "/utf-8", "/MT", "/W4", "/WX",
            "/D_CRT_SECURE_NO_WARNINGS",
            f"/I{addon / 'include'}", f"/I{core / 'include'}",
            "/Feinvoice.exe", str(source), str(addon_lib), str(core_lib),
            "/link", *native_libs,
        ], cwd=work, check=True)
        environment = dict(os.environ)
        environment.pop("EMON_FINANCIAL_PACK_DIR", None)
        subprocess.run([str(Path(work) / "invoice.exe"), str(invoice)],
                       cwd=work, env=environment, check=True)


if __name__ == "__main__":
    main()
