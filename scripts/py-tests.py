"""Builds the Python module tenon into a virtualenv under target/, checks its stub tenon-py/tenon.pyi
and runs its tests.

python -I scripts/py-tests.py [PYTEST ARGS...]      UPDATE_GOLDEN=1 writes the stub
"""
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VENV = ROOT / "target" / "py-venv"
CRATE = ROOT / "tenon-py"
# One version: another may write the stub otherwise.
MATURIN = "1.17.0"


def check_stub(python, env):
    written = CRATE / "tenon.pyi"
    with tempfile.TemporaryDirectory() as out:
        cmd = [str(python), "-m", "maturin", "generate-stubs", "-q", "-m", str(CRATE / "Cargo.toml"), "--no-default-features", "-F", "module,stubs", "-o", out]
        subprocess.run(cmd, env=env, check=True)
        stub = (Path(out) / "tenon" / "__init__.pyi").read_text(encoding="utf-8")
    if os.environ.get("UPDATE_GOLDEN") == "1":
        written.write_bytes(stub.encode("utf-8"))
    elif written.read_text(encoding="utf-8") != stub:
        sys.exit(f"{written} is not the stub of the module; write it with UPDATE_GOLDEN=1 python -I scripts/py-tests.py")


def main():
    bin_dir = VENV / ("Scripts" if os.name == "nt" else "bin")
    python = bin_dir / ("python.exe" if os.name == "nt" else "python")
    if not python.exists():
        subprocess.run([sys.executable, "-m", "venv", "--system-site-packages", str(VENV)], check=True)
    env = dict(os.environ, VIRTUAL_ENV=str(VENV), PATH=f"{bin_dir}{os.pathsep}{os.environ['PATH']}")
    env.pop("CONDA_PREFIX", None)
    for package, version, wanted in [("pytest", "", "pytest"), ("maturin", MATURIN, f"maturin=={MATURIN}")]:
        found = subprocess.run([str(python), "-m", package, "--version"], env=env, capture_output=True, text=True)
        if found.returncode != 0 or version not in found.stdout.split() + [""]:
            subprocess.run([str(python), "-m", "pip", "install", "-q", wanted], env=env, check=True)
    subprocess.run([str(python), "-m", "maturin", "develop", "-q", "--release", "-m", str(CRATE / "Cargo.toml")], env=env, check=True)
    check_stub(python, env)
    sys.exit(subprocess.run([str(python), "-m", "pytest", "-q", str(CRATE / "tests"), *sys.argv[1:]], env=env, cwd=ROOT).returncode)


if __name__ == "__main__":
    main()
