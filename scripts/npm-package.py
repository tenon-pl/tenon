"""Assembles the npm package `tenon-lang` (tenon-web/npm/ and the WebAssembly of tenon-web) in OUT.

python -I scripts/npm-package.py [OUT] [--wasm WASM]      OUT defaults to target/npm.
Without --wasm it builds the WebAssembly first:
cargo build --profile web --target wasm32-unknown-unknown -p tenon-web.
Then `npm pack OUT` makes the tarball, `npm publish OUT` publishes it, and
`node --test tenon-web/tests/package.test.mjs` tests it (TENON_NPM=OUT for another OUT).
"""

import argparse
import json
import pathlib
import shutil
import subprocess
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
NPM = ROOT / "tenon-web" / "npm"
WASM = ROOT / "target" / "wasm32-unknown-unknown" / "web" / "tenon_web.wasm"
SOURCES = ["index.js", "worker.js", "index.d.ts", "README.md"]
LICENSES = ["LICENSE-MIT", "LICENSE-APACHE"]


def package(version: str) -> dict:
    return {
        "name": "tenon-lang",
        "version": version,
        "description": "The Tenon language with its std, run from JavaScript through WebAssembly",
        "type": "module",
        "main": "./index.js",
        "types": "./index.d.ts",
        "exports": {".": {"types": "./index.d.ts", "default": "./index.js"}, "./tenon.wasm": "./tenon.wasm"},
        "files": ["index.js", "worker.js", "index.d.ts", "tenon.wasm", "LICENSE-MIT", "LICENSE-APACHE"],
        "engines": {"node": ">=18"},
        "license": "MIT OR Apache-2.0",
        "repository": {"type": "git", "url": "git+https://github.com/tenon-pl/tenon.git", "directory": "tenon-web"},
        "homepage": "https://github.com/tenon-pl/tenon",
        "keywords": ["tenon", "language", "interpreter", "repl", "wasm"],
    }


def main() -> None:
    args = argparse.ArgumentParser(description="Assembles the npm package tenon-lang.")
    args.add_argument("out", nargs="?", type=pathlib.Path, default=ROOT / "target" / "npm")
    args.add_argument("--wasm", type=pathlib.Path, help="tenon_web.wasm, already built")
    a = args.parse_args()
    wasm = a.wasm
    if wasm is None:
        subprocess.run(["cargo", "build", "--profile", "web", "--target", "wasm32-unknown-unknown", "-p", "tenon-web"], cwd=ROOT, check=True)
        wasm = WASM
    if not wasm.is_file():
        sys.exit(f"no file {wasm}")
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    out = a.out
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    for name in SOURCES:
        shutil.copy(NPM / name, out / name)
    for name in LICENSES:
        shutil.copy(ROOT / name, out / name)
    shutil.copy(wasm, out / "tenon.wasm")
    (out / "package.json").write_text(json.dumps(package(version), indent=2) + "\n", encoding="utf-8")
    print(f"tenon-lang {version} in {out}")


if __name__ == "__main__":
    main()
