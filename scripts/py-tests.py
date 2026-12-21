"""Builds the Python module tenon into a virtualenv under target/, checks its stub tenon-py/tenon.pyi
and runs its tests.

python -I scripts/py-tests.py [PYTEST ARGS...]
"""
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VENV = ROOT / "target" / "py-venv"
CRATE = ROOT / "tenon-py"


def main():
    bin_dir = VENV / ("Scripts" if os.name == "nt" else "bin")
    python = bin_dir / ("python.exe" if os.name == "nt" else "python")
    if not python.exists():
        subprocess.run([sys.executable, "-m", "venv", "--system-site-packages", str(VENV)], check=True)
    env = dict(os.environ, VIRTUAL_ENV=str(VENV), PATH=f"{bin_dir}{os.pathsep}{os.environ['PATH']}")
    env.pop("CONDA_PREFIX", None)
    # An older maturin, from the system site packages, has no `generate-stubs`.
    for package, probe in [("pytest", ["--version"]), ("maturin", ["generate-stubs", "--help"])]:
        if subprocess.run([str(python), "-m", package, *probe], env=env, capture_output=True).returncode != 0:
            subprocess.run([str(python), "-m", "pip", "install", "-q", "-U", package], env=env, check=True)
    subprocess.run([str(python), "-m", "maturin", "develop", "-q", "--release", "-m", str(CRATE / "Cargo.toml")], env=env, check=True)
    stub = [str(python), "-I", str(CRATE / "stubs.py"), str(CRATE / "Cargo.toml"), "tenon", str(CRATE / "tenon.pyi"), "--check"]
    if subprocess.run(stub, env=env).returncode != 0:
        sys.exit(1)
    sys.exit(subprocess.run([str(python), "-m", "pytest", "-q", str(CRATE / "tests"), *sys.argv[1:]], env=env, cwd=ROOT).returncode)


if __name__ == "__main__":
    main()
