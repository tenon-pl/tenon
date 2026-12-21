"""Writes the type stub of a Python module built with tenon-py, or checks the written one.

python -I stubs.py MANIFEST MODULE OUT [--check]

MANIFEST is the module crate's Cargo.toml and OUT the stub file, `MODULE.pyi` beside it, which
maturin puts into the wheel. It runs `maturin generate-stubs` (pyo3's `experimental-inspect`), and
needs maturin and the built module MODULE in the running Python. pyo3 leaves out exceptions, which
come from the module, and marks a module with `#[pymodule_init]` incomplete: the mark is dropped
once every public name of the module is in the stub.
"""
import ast
import importlib
import inspect
import subprocess
import sys
import tempfile
import types
from pathlib import Path

def generated(manifest, module):
    with tempfile.TemporaryDirectory() as out:
        cmd = [sys.executable, "-m", "maturin", "generate-stubs", "-q", "-m", manifest, "-F", "pyo3/experimental-inspect", "-o", out]
        subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL)
        return (Path(out) / module / "__init__.pyi").read_text(encoding="utf-8")


def docstring(doc, indent):
    lines = inspect.cleandoc(doc).splitlines()
    return "\n".join([f'{indent}"""', *(f"{indent}{l}" if l else "" for l in lines), f'{indent}"""'])


def dotted(node):
    """The name `a.b.c` an expression of names and attributes is, None for any other expression."""
    if isinstance(node, ast.Name):
        return node.id
    if isinstance(node, ast.Attribute):
        base = dotted(node.value)
        return base and f"{base}.{node.attr}"
    return None


def quoted_modules(stub):
    """The modules the quoted annotations of the stub's functions name: `collections.abc` for
    `"collections.abc.Callable[[str], object]"`."""
    modules = set()
    for f in ast.walk(stub):
        if not isinstance(f, ast.FunctionDef):
            continue
        a = f.args
        args = [*a.posonlyargs, *a.args, *a.kwonlyargs, *filter(None, [a.vararg, a.kwarg])]
        for ann in [x.annotation for x in args] + [f.returns]:
            if not (isinstance(ann, ast.Constant) and isinstance(ann.value, str)):
                continue
            expr = ast.parse(ann.value, mode="eval")
            inner = {id(n.value) for n in ast.walk(expr) if isinstance(n, ast.Attribute)}
            for node in ast.walk(expr):
                if isinstance(node, ast.Attribute) and id(node) not in inner and dotted(node.value):
                    modules.add(dotted(node.value))
    return modules


def completed(stub, module):
    m = importlib.import_module(module)
    names = [n for n in dir(m) if not n.startswith("_") and not isinstance(getattr(m, n), types.ModuleType)]
    tree = ast.parse(stub)
    defined = set()
    for node in tree.body:
        if isinstance(node, (ast.ClassDef, ast.FunctionDef)):
            defined.add(node.name)
        elif isinstance(node, (ast.Assign, ast.AnnAssign)):
            defined.update(t.id for t in getattr(node, "targets", [getattr(node, "target", None)]) if isinstance(t, ast.Name))
    lines = stub.splitlines(keepends=True)
    edits = []
    exceptions = []
    for n in names:
        x = getattr(m, n)
        if isinstance(x, type) and issubclass(x, BaseException) and n not in defined:
            exceptions.append(f"class {n}({x.__bases__[0].__name__}):\n{docstring(x.__doc__ or '', '    ')}\n\n")
            defined.add(n)
    missing = [n for n in names if n not in defined]
    if missing:
        sys.exit(f"stubs.py: the stub of {module} has no {', '.join(missing)}")
    if exceptions:
        first = next((c for c in tree.body if isinstance(c, ast.ClassDef)), None)
        at = min([first.lineno, *(d.lineno for d in first.decorator_list)]) - 1 if first else len(lines)
        edits.append((at, at, exceptions))
    for node in tree.body:
        if isinstance(node, ast.FunctionDef) and node.name == "__getattr__" and node.returns is not None and ast.unparse(node.returns) == "Incomplete":
            start = node.lineno - 1
            while start > 0 and not lines[start - 1].strip():
                start -= 1
            edits.append((start, node.end_lineno, []))
        elif isinstance(node, ast.ImportFrom) and node.module == "_typeshed" and [a.name for a in node.names] == ["Incomplete"]:
            edits.append((node.lineno - 1, node.end_lineno, []))
    imported = {a.name for node in tree.body if isinstance(node, ast.Import) for a in node.names}
    imports = [f"import {i}\n" for i in sorted(quoted_modules(tree) - imported)]
    if imports:
        at = next((n.lineno - 1 for n in tree.body if isinstance(n, (ast.Import, ast.ImportFrom))), None)
        if at is None:
            doc = tree.body[0] if tree.body and isinstance(tree.body[0], ast.Expr) and isinstance(tree.body[0].value, ast.Constant) else None
            at, imports = (doc.end_lineno, ["\n", *imports]) if doc else (0, [*imports, "\n"])
        edits.append((at, at, imports))
    for start, stop, new in sorted(edits, key=lambda e: (e[0], e[1]), reverse=True):
        lines[start:stop] = new
    stub = "".join(lines)
    if any(isinstance(n, ast.Name) and n.id == "Incomplete" for n in ast.walk(ast.parse(stub))):
        sys.exit(f"stubs.py: the stub of {module} still uses Incomplete")
    return stub


def main():
    args = [a for a in sys.argv[1:] if a != "--check"]
    if len(args) != 3:
        sys.exit(__doc__)
    manifest, module, out = args
    stub = completed(generated(manifest, module), module)
    out = Path(out)
    if "--check" not in sys.argv:
        out.write_bytes(stub.encode("utf-8"))
    elif not out.exists() or out.read_bytes().decode("utf-8") != stub:
        sys.exit(f"stubs.py: {out} is not the stub of the module as built; write it with: python -I {Path(__file__).name} {manifest} {module} {out}")


if __name__ == "__main__":
    main()
