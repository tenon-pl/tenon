"""
Checks and runs Tenon programs (https://github.com/tenon-pl/tenon), with its standard library std.

run(source) reads, checks and runs a program and gives its value; check(source) gives its
warnings; Program reads and checks once to run many times; Session is an interactive session.
Errors are tenon.Error. Programs import the module std.sys after use_sys().
"""

import collections.abc
from collections.abc import Sequence
from typing import Any, final

class Error(Exception):
    """
    An error of reading, checking or running a program; its text is the line `tenon` writes for it.
    """

@final
class Foreign:
    """
    A value of a foreign type a library registers (std's `dict` among them): `str` is its `show`,
    `==` its `eq`. Not hashable; used only in the thread that made it.
    """
    def __eq__(self, other: object, /) -> bool: ...
    def __repr__(self, /) -> str: ...
    def __str__(self, /) -> str: ...
    @property
    def type_name(self, /) -> str:
        """
        The name of its type.
        """

@final
class Function:
    """
    A function value, which Python cannot call.
    """
    def __repr__(self, /) -> str: ...

@final
class Program:
    """
    Program(source): `source` read and checked once (as the module `program`), run as often as
    wanted; raises Error where reading or checking fails. Used only in the thread that made it.
    """
    def __new__(cls, /, source: str) -> Program: ...
    def run(self, /, max_depth: int | None = None, output: "collections.abc.Callable[[str], object] | None" = None) -> Any:
        """
        Runs the program once and gives its value, `None` where it gives none.

        max_depth: the largest number of nested calls, 2000 when None.
        output: called with each text the program writes (each line `print` writes, with its
        newline); when None, the text goes to `sys.stderr`.
        Raises Error where the run fails (`assert`, recursion depth, a library function).
        """
    @property
    def value_type(self, /) -> str | None:
        """
        The type of the program's value, as the language writes it (`"(num, [num])"`); None where it
        gives no value.
        """
    @property
    def warnings(self, /) -> list[str]:
        """
        The warnings of reading and checking the source.
        """

@final
class Session:
    """
    Session(): an interactive session, a program that grows an item at a time (`tenon repl`). Used
    only in the thread that made it.
    """
    def __new__(cls, /) -> Session: ...
    def browse(self, /, module: str | None = None) -> str:
        """
        The functions, types, traits and variables of the module `module`, the session's own module
        where None (`:browse`).
        """
    def complete(self, /, prefix: str) -> list[str]:
        """
        The names visible to the program that start with `prefix`, fields (`.FIELD`) too, sorted.
        """
    def feed(self, /, text: str, output: "collections.abc.Callable[[str], object] | None" = None) -> Any:
        """
        Reads, checks and runs the items of `text` as the next item and gives the value its statement
        gives; definitions, imports and assignments give None.

        output: called with each text the item writes; when None, the text goes to `sys.stderr`.
        Raises Error, and the session goes back to before this item, where it fails.
        """
    @property
    def history(self, /) -> str:
        """
        The items read successfully, as `:save` writes them.
        """
    def info(self, /, name: str) -> str:
        """
        What the name `name` is, each of its meanings: a function's module, comment, signature and
        definition; a variable's type and value; a type, trait or module's comment and source (`:i`).
        """
    def load(self, /, module: str, output: "collections.abc.Callable[[str], object] | None" = None) -> Any:
        """
        Reads the module `module` as `(import MODULE)`, again where it was read before (`:load`);
        `output` as for `feed`.
        """
    def show(self, /) -> str:
        """
        The program so far, an item a line (`:show`).
        """
    @property
    def shown(self, /) -> str | None:
        """
        The value of the last `feed` or `load` as its type's `show` writes it (text quoted, a
        function value its type); None where it gave no value or failed.
        """
    def type_of(self, /, expr: str) -> str:
        """
        The type of the expression `expr`, as the language writes it (`:t`).
        """
    @property
    def warnings(self, /) -> list[str]:
        """
        The warnings of the last `feed` or `load`; empty after an error.
        """

@final
class Tagged:
    """
    Tagged(tag, value=None): a value of a sum type other than `X?`, its tag and the value it carries
    (None for a tag with no value); `==` compares both. Not hashable.
    """
    def __eq__(self, other: object, /) -> bool: ...
    def __new__(cls, /, tag: str, value: Any | None = None) -> Tagged: ...
    def __repr__(self, /) -> str: ...
    @property
    def tag(self, /) -> str:
        """
        The tag's name.
        """
    @property
    def value(self, /) -> Any | None:
        """
        The value the tag carries, None where it carries none.
        """

def check(source: str) -> list[str]:
    """
    Reads and checks `source` without running it and gives its warnings; raises Error where reading
    or checking fails.
    """

def run(source: str, max_depth: int | None = None, output: "collections.abc.Callable[[str], object] | None" = None) -> Any:
    """
    Reads, checks and runs `source` (the module `program`) and gives its value, `None` where it gives
    none; the same as `Program(source).run(max_depth, output)`.

    max_depth: the largest number of nested calls, 2000 when None.
    output: called with each text the program writes; when None, the text goes to `sys.stderr`.
    Raises Error where reading, checking or running fails. Warnings are dropped.
    """

def use_sys(args: Sequence[str] | None = None) -> None:
    """
    Lets programs import the module std.sys (files, standard input, arguments); `args` (a list of
    str, empty when None) are the arguments of every program run after it.

    The first call comes before the first program or session, else it raises Error; a later call
    changes the arguments.
    """
