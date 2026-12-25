# Lexical structure and syntax

See also: [Names and modules](modules.md) for how names are looked up; [Values, types and pipelines](pipeline.md#foreign) section 4 for foreign types and the types of literals.

The examples in this file run after the set of junction definitions from [Evaluation](evaluation.md#choosing) section 3.2:

```tenon setup
(def @junction (apply step x) (step x))                       # (apply step:a->b x:a) b
(def @junction (map step l) (list.map step l))                # (map step:a->b l:[a]) [b]
(def @junction (each step l) (list.flat_map step l))          # (each step:a->[b] l:[a]) [b]
(def @junction (keep_some step l) (list.filter_map step l))   # (keep_some step:a->b? l:[a]) [b]
(def @convert (some x) (opt.some x))                          # (some x:a) a?
(def @convert (one x) (list.one x))                           # (one x:a) [a]
```

<a id="lexical"></a>
## 1. Lexical structure: names, symbol strings, numbers, floats, strings and tokens

Source text is made of names, symbol strings, numbers, floats, strings and a few other tokens.

- Whitespace only separates. From `#` to the end of the line is a comment. Newlines separate top-level items (section 2).
- A **name** starts with a letter or `_` and contains only letters, digits and `_`: `max_size`, `use_cache`, `x2`, `_x`. `_` alone is no name: it is a word of the language that a pattern writes where it binds nothing (section 6) and a type where the check infers a part (section 4). A name may carry its module, written as a **full name** `MODULE.NAME` ([Names and modules](modules.md#modules) section 2), of whose module the front may be left out ([Names and modules](modules.md#lookup) section 4).
- The **symbol characters** are `! $ % & * + , - . / : < = > ? @ ^ | ~`. A run of symbol characters is read as one whole token; it is never split. A run that is exactly one of these is a syntax token:

  | Token | Use |
  |---|---|
  | `\|>` | separates the steps of a pipeline |
  | `=` | definition and assignment |
  | `:` | writes a type |
  | `,` | separates the positions of a tuple and the elements of a bracket literal |
  | `@` | writes an attribute |
  | `->` | writes a function type |
  | `...` | writes a parameter that takes several arguments |
  | `.` | right before a name, a field; alone, no use |

- A **field** is a `.` with a name right after it, one token: `.balance`, or with its type before it `.account.balance`, with no white space inside ([Sum types, case and type definitions](sums.md#fields) section 8). The `.` is a run of its own only where no other symbol character stands beside it: `|>.x` is the operator name `|>.` and `x`; write `|> .x`, and `, .x`, `-(.x)`. A field stands apart from a value before it: `(f x).b` is an error; write `(.b (f x))`.
- Every other run is an **operator name**: `+`, `==`, `||`, `|`, `+.`, `<=>`, `=-` are each one operator name. So:
  ```text
  a+b       # three words: a, +, b
  !!3       # the operator name !! and 3 (an error); write !(!3)
  !-a       # !- and a; write !(-a)
  x=-1      # x, =-, 1; write x = -1
  (a,-b)    # ,- is one operator name; write (a, -b)
  ```
- **Numbers** (integer literals): decimal digits, or hex digits after `0x` (`0x1f`). A part that follows the digits directly and starts with a letter or `_` is a **suffix**: `3u8`; one that starts with `a`–`f` must be separated by `_`. A number without a suffix is a `num` (a `u64`).
- **Floats** (float literals): decimal digits, `.`, decimal digits, with digits needed on both sides of the point, and an optional exponent: `1.5`, `2.0e-3`, `1.5_f32`. A float without a suffix is an `f64`. There are no negative literals: `-1.5` and `-1` are the prefix `-` applied (section 5).
- A **string** is written in double quotes: `"n is at most 6"`. It knows four escapes: `\"` is a quote, `\\` a backslash, `\n` a line end and `\t` a tab. It ends on its line; std gives it the type `text`.
- A string in **three quotes** `"""..."""` is raw and may span lines: `"""C:\temp\new"""` ([below](#raw-strings)).
- `inf` and `nan` are `extern`s of module `std.num`.
- A **bracket literal** writes a value by its elements, separated by commas, between `[ ]` or `{ }`: `[1, 2, 3]`, `[]`. What it builds is given by the `(literal ...)` item of its pair (section 8): std makes `[...]` a list, `[]` the empty list `empty`; std gives `{...}` no meaning.

<details>
<summary>Examples</summary>

Each line run on its own:

```tenon
(print 0x1f 3u8 1.5e3 2.0e-3 1.5_f32)   # writes 31 3 1500.0 0.002 1.5
(print "a # b; (c)" "say \"hi\"")       # writes a # b; (c) say "hi"
"a\tb\n"                                # "a\tb\n"
x=-1                                    # error: =- is no infix operator here: no visible (infix ...) declares it
x = 1_000                               # error: 1_000: a suffix is a name after the digits, and _ does not group digits
```

</details>

<details>
<summary>Details</summary>

**Names**

- Names have no symbol characters, so `a-b` is the three words `a`, `-`, `b` (`a - b`), and `x/2` is `x / 2`.
- A full name is names joined by `.`, with no whitespace on either side of each `.`: everything before the last `.` is the module, the last part the name (`a.b.c` is `c` of module `a.b`, [Names and modules](modules.md#modules) section 2).
- A name followed directly by `::NAME ...` is a **Rust path** (`tenon_std::num::add`), one token. It is written only in `@rust PATH` and `(rust MODULE)` of registered sources ([The standard library (std)](std.md#rust-paths)).

**Symbol strings and operator names**

- `(`, `)`, `[`, `]`, `"`, `#` are not symbol characters.
- An operator name may carry a module: `num.+` is one token (a name, `.`, and the symbol string right after), used like the short name (section 7).
- A name written together with symbols is not one name: `(def (add+ x) ...)` is an error.

**Type positions**

- Type positions are read by the type grammar (section 4).
- A type cuts `:`, `<`, `>`, `|`, `?`, `->`, `,`, `...` out of a symbol string as needed, so the `??` of `X??`, `a?)`, the `?>` of `(type t <a: num?>)` and the `->` of `x:num?->num` are all read as types.
- Expressions do not cut.

**Numbers**

- Digits are read as far as possible in their base; hex digits may be either case (`0x1F`).
- `0xff_b8` is `0xff` with suffix `b8`.
- `_` may separate the suffix; without the `_`, the suffix is a name without a module.
- A suffix that starts with `a`–`f` (either case) must be separated by `_`: write `12_f32`. So a suffix is written the same way after decimal and hex digits.
- `_` cannot group digits: `1_000` is an error.
- A number without a suffix is a number of its type, std's `num`: `9223372036854775807` is the largest, and larger is a read error. In hexadecimal it is the bits of the type's width: `0xffffffffffffffff` is -1 (section 8).
- A `-` right before the decimal digits of a literal of a signed type is part of the literal, so the least number is written `-9223372036854775808`. In all other places (`-x`, `-(5)`, `-0x5`, `-1.5`, `-1u8`) it is the prefix operator (section 8).
- Its type comes from a visible `(literal ...)` item (section 8):
  - without a suffix, the type of `(literal integer TYPE)` (std's `num`);
  - with a suffix, the type given by the item that binds that suffix.
- Messages write it back as written (`0x1f`, `3u8`); `print` writes its value.

**Floats**

- More forms: `0.5`, `3.0`, `007.25`. The exponent is `e` or `E`, optionally `+` or `-`, then decimal digits (`1.5e3`, `2.0e-3`, `1.0E+5`).
- These are not floats:
  ```text
  1.       # the number 1 followed by . (an error)
  .5       # an error
  1e3      # no point: 1 with suffix e3 (an error; write 1_e3)
  1.5e     # no digits after e: e starts a suffix (an error; write 1.5_e)
  0x1.5    # no point is read after 0x: 0x1 followed by .5
  ```
- So floats do not clash with full names `MODULE.NAME`: module names do not start with a digit.
- Suffixes follow the rule for integers: `1.5_f32`; one starting with `a`–`f` needs `_` (`1.5f32` is an error).
- The value of a float without a suffix is the `f64` read with correct IEEE 754 rounding:
  - anything smaller than the smallest positive number reads as `0.0`;
  - one larger than the largest finite value is a read error.
- Its type is the type of `(literal float TYPE)` (std's `f64`, section 8); with a suffix, the type given by `(literal float SUFFIX MODULE.FN)`.
- Messages write it back as written (`1.50`, `2.0e-3`); `print` writes its value.
- The prefix `-` is a method of `arith` ([Expressions](expressions.md#arithmetic) section 2).

**Strings**

- `#`, parentheses, whitespace, `;` and symbols inside a string are part of it.
- Messages write it back as written, with its quotes and escapes, one that spans lines as a string in `"` on one line; `print` writes its content.
- The type of a string literal comes from a visible `(literal string TYPE MODULE.FN)` (section 8); std's is `text` of module `std.io`.
- Like a number, a string is an item: it can be written wherever a value is taken, whatever the parameter's type is written as:
  - a parameter that takes text (the message of `assert`, the value of `print`, `s:text` of a `def`);
  - a parameter whose type is a type variable or not written (`(id "x")`, `(f "y")` after `(def (f s) s)`);
  - a list parameter, made into a list holding only it by the junction rules: `(distinct "a")` gives `[a]`;
  - a tuple position, an operand of an expression, a step, or a top-level statement alone (its value is this text).
- A string that does not fit its position is a type error at check time.

<a id="raw-strings"></a>
**Strings in three quotes**

```tenon
usage = """
    usage: tool [--all] FILE
      --all   print "everything"
    path: C:\temp\new
    """
(print usage)
```

- Everything between the quotes is text as written: `\`, `"`, `#`, parentheses and line ends. There are no escapes. A line end is `\n`, also in a file with `\r\n`.
- When the rest of the line after the opening quotes is blank, the text starts on the next line.
- When only white space stands before the closing quotes on their line, the text ends at the end of the line before, and that white space is taken away from the start of every line of the text (but not from a text that starts right after the opening quotes, on that line). So `usage` above starts with `usage:`, and its second line with two spaces. A line that does not start with the same white space is an error; a blank line may be shorter.
- When something else stands before the closing quotes, nothing is taken away: `"""a`, then ` b"""`, is `"a\n b"`.
- A text that has three quotes in a row is written in four, or in more: the closing quotes are the first as many in a row as the opening ones. Quotes right before them belong to the text: `"""say "hi""""` is `"say \"hi\""`.
- `""` is the empty string. A text that starts with a quote, or an empty one, starts on the next line.
- It is a string literal in every other way: it has the same type, and `(literal string ...)` converts it.

**`inf`, `nan` and `empty`**

- `inf` and `nan` are not literals but `extern`s without parameters in module `std.num`, giving the `f64` +∞ and NaN ([The standard library (std)](std.md#num) section 5). `-inf` is the prefix `-` applied to `inf`.
- Their names are looked up by the usual rules ([Names and modules](modules.md#lookup) section 4):
  - the full name `num.inf` can be written;
  - a parameter may be named `inf`, and is then the parameter in the body;
  - after the program defines `inf` in its own module, `inf` without a module is the program's, and std's is `num.inf`.
- `print` and messages write it `inf`, also where it is written `num.inf`.
- The empty list is likewise the value given by `empty`, a function without parameters of module `std.list` ([Values, types and pipelines](pipeline.md#lists) section 2); `[]` writes it too.

**Other tokens**

- `( )`; and the delimiters `[ ] { }`, which in a type enclose a type's notation (section 4) and in an expression a bracket literal (section 8).
- A type's notation is written only in types: std's `[X]` and `X?` (section 4); in an expression the same symbols are operator names.
- On the right side of `(type NAME ...)`, `<` `>` enclose a sum type, `|` separates its options, and `:` writes the type of the value an option carries (`(type (opt a) <none | some: a>)`, [Sum types, case and type definitions](sums.md#sum-types) section 1). Elsewhere `<`, `>` and `|` are operator names; `:` alone writes a type (the table above).
- Any other character (such as `;`) is an error.

**Errors**

- `a name part starts with a letter or _: x.2`
- `!! is no prefix operator here: ...` (`!!3`)
- `a name is letters, digits and _, an operator name only symbols: add+`
- `write 12_f32: a suffix that starts with a-f is separated by _`; for floats `write 1.5_f32: ...`, and `write 1_e3: ...`, `write 1.5_e: ...`
- `1_000: a suffix is a name after the digits, and _ does not group digits`
- `0x: 0x is followed by hex digits`: `0x` with no hex digits after it
- `9223372036854775808: number too large; num literals are at most 9223372036854775807`; `-9223372036854775809: number too small; num literals are at least -9223372036854775808`; `0x10000000000000000: number too large; num literals are at most 0xffffffffffffffff in hexadecimal`
- `number too large: 1.0e309; a float without a suffix is at most 1.7976931348623157e308`
- `unexpected . after the pipeline` (`1.`); `expected a name or (, found .` (`.5`)
- `unknown escape \q in a string: only \", \\, \n and \t are read`: any `\` other than in those four
- `unclosed string: "abc`: a string not closed at the end of the line, or one in three quotes not closed at the end of the source, at its opening quotes
- `this line of a text does not start with the white space before its closing """`: a line of a string in three quotes indented less than its closing quotes, or with tabs for spaces
- `unclosed form: (print (1`: a parenthesis not closed at the end of the source, the first such one
- `unexpected ): it closes no (`: a `)` after the item it would close is closed
- `1 + "x" has operands of two types: num and text` (`(1 + "x")`)
- `filter takes c:a->num; "x" gives text, not a num`: a string in a position of function type (`(filter "x" empty)`)
- `unexpected character ';' in pipeline`

</details>

<a id="lines"></a>
## 2. One item per line

A program is read by lines: a top-level item runs to the end of the line, and newlines separate items.

- An item can span lines in only three ways:
  - a parenthesis or a bracket not yet closed: `(def ...)` written over several lines is read up to the `)` that matches the opening `(`, `[1,` on to its `]`;
  - a string in three quotes not yet closed (section 1);
  - continuing with `|>`: when a line ends with `|>`, or the next line starts with `|>`, the next line is read on; blank lines and comments between are skipped either way.
- `;` does not separate items (it is an error).
- A bracket left open where the parentheses alone close every item is read where it is written: `(def (f g:[num) g)` is the error `expected ] after a type, found )`, not an unclosed item.

```text
3
  |> (print "a")
  |> show
```

This is one item: it writes `a` and gives the text `3` (using the junctions of [Evaluation](evaluation.md#choosing) section 3.2).

<a id="grammar"></a>
## 3. Grammar

The grammar of items, steps, expressions and types.

```text
source  := item*                           # a program ([Programs](program.md#program) section 1), each item to the end of its line (section 2)
item    := def | NAME (':' TYPE)? '=' arg | '(' 'import' '@qualified'? MODULE ')' | literal | typedef | trait | impl | fixity | statement   # NAME may be a full name M.n ([Names and modules](modules.md#modules) section 2)
MODULE  := NAME ('.' NAME)*                # a module's name ([Names and modules](modules.md#modules) section 2)
literal := '(' 'literal' ('integer' | 'float') NAME FN? ')' | '(' 'literal' 'string' NAME FN ')' | '(' 'literal' ('"[_]"' | '"{_}"') FN FN ')'   # binding literals (section 8): a type, or a suffix; FN the function that converts, a full name MODULE.FN; for a bracket pair the functions that build its values
fixity  := '(' 'infix' ('left' | 'right' | 'none') DIGIT OP+ ')' | '(' 'prefix' DIGIT OP+ ')'   # operator declarations (section 7)
typedef := '(' 'type' ('@derive' NAME | '@default' NAME)* (NAME | '(' NAME PARAM+ ')') SUM ')'   # type definitions ([Sum types, case and type definitions](sums.md#type-definitions) section 2); a registered source may also write '@written' STRING and '@rust' 'Option'
trait   := '(' 'trait' '(' NAME PARAM ')' method+ ')'          # traits ([Traits and impls](traits.md#trait) section 1); PARAM is a name without a module, the parameters of a head distinct
method  := ('@pure' | '@prefix')* '(' (NAME | OP) (NAME ':' TYPE)* ')' TYPE   # a method signature; its types may use the trait's parameter
impl    := '(' 'impl' '(' NAME HEAD ')' def+ ')'               # impls ([Traits and impls](traits.md#impl) section 2); registered sources may also write extern
HEAD    := FOREIGN | DEFINED | '(' (FOREIGN | DEFINED) NAME+ ')' | NOTATION   # the names that name no type are its parameters, all distinct; a NOTATION here has them in its holes: [a], a?
statement := program
program := step ('|>' step)*               # a sequence, giving the value the last step gives, whatever its type
step    := NAME                            # a function without parameters (including one defined by def), or the value of a variable or parameter ([Function definitions](functions.md#calls-closures) section 3)
         | READ                            # the function that reads a field ([Sum types, case and type definitions](sums.md#fields) section 8)
         | CHANGE                          # gives the value before it with those fields changed ([Sum types, case and type definitions](sums.md#fields) section 8)
         | expr                            # a written value: a literal or an operator expression ([Expressions](expressions.md#operators) section 1)
         | NAME (':' TYPE)? '=' arg        # assign to a global variable: the right side is the argument of a value parameter of that variable's type; bind a local variable: the right side is a step ([Variables and scope](variables.md#assignment-rhs) section 6); the type is checked against the value, a function type binds a function variable ([Variables and scope](variables.md#typed-names) section 8)
         | NAMES '=' arg                   # take a tuple apart ([Tuples](tuples.md#binding) section 3); NAMES := '(' (BIND | NAMES) (',' (BIND | NAMES))+ ')', BIND := NAME (':' TYPE)? | '_'
         | '(' FUNC arg* last? ')'         # a function call ([Function definitions](functions.md#calls-closures) section 3)
         | '(' program ')'                 # a group: a nested sequence
         | '(' 'case' (PAT BODY)+ X? ')'   # take apart a value of a sum type or a tuple by patterns ([Sum types, case and type definitions](sums.md#case) section 4); PAT := TAG | '(' TAG P ')' | '(' TAG '(' TAKE (',' TAKE)* ')' ')' | '(' P (',' P)+ ')' | '_', P := PAT | BIND, TAKE := P '=' FIELD, BODY and X are each one arg
last    := NAME | '(' program ')'          # the last argument written out ([Function definitions](functions.md#calls-closures) section 3)
expr    := operand (OP operand)*          # an operator expression: calls written infix and prefix ([Expressions](expressions.md#operators) section 1); first read only literally as a flat run, its structure given by the visible declarations (sections 5 and 7)
operand := OP* atom                        # an operator right next to its operand is prefix
atom    := NUM | STRING                    # literals
         | arg                             # an operand: the argument of a value parameter, its type given by the check
arg     := NAME | NUM | STRING | TUPLE     # an argument: a name, a literal, a tuple ([Tuples](tuples.md))
         | BRACKET                         # a bracket literal (section 8)
         | '(' FUNC arg* last? ')'         # a call
         | READ                            # a function value, as a function's name
         | CHANGE                          # a function value, or the value before it changed
         | '(' TAG '(' FIELD '=' arg (',' FIELD '=' arg)* ')' ')'   # the call of a tag that has these fields ([Sum types, case and type definitions](sums.md#fields) section 8)
         | '(' program ')'                 # a pipeline in parentheses: a sequence, giving the value of its last step
BRACKET := '[' (arg (',' arg)*)? ']' | '{' (arg (',' arg)*)? '}'   # each element one item, read as a position of a tuple is (section 8)
FIELD   := '.' NAME                        # one token, no white space after the '.' (section 1)
READ    := FIELD | '.' TYPENAME FIELD      # one token; TYPENAME a type definition's name, may have a module M.NAME; FUNC may be a READ
CHANGE  := '(' READ '=' arg (',' READ '=' arg)* ')'
OP      := operator name, may have a module M.SYM   # a symbol string that is not a reserved symbol string (section 1)
def     := '(' 'def' ATTR* '(' (NAME | OP) param* ')' body? ')'    # define a function ([Function definitions](functions.md)); with no body there is no result
ATTR    := '@inline' | '@prefix' | '@junction' | '@convert' | '@export'   # attributes of def (below)
param   := NAME | NAME ':' TYPE            # for TYPE see the types below ([Function definitions](functions.md#function-values) section 8)
body    := program                         # there is only one kind of function body; its result type is given by the check
TYPE    := FOREIGN | '(' FOREIGN ATYPE+ ')' | DEFINED | '(' DEFINED ATYPE+ ')' | NOTATION | '(' TYPE (',' TYPE)+ ')' | TYPE '->' TYPE | '(' TYPE ')' | '_'   # '_' a part the check infers (section 4), only in the types of `param`, of a `step` and an `item` that bind a name, and of `BIND`
NOTATION := OPEN (TYPE | SYMS)* CLOSE | TYPE SYMS   # a type's notation as its source declares it (section 4): closed, [X], or postfix, X?
SUM     := '<' TAG (':' CARRIED)? ('|' TAG (':' CARRIED)?)* '>'   # sum types, only as the right side of a typedef ([Sum types, case and type definitions](sums.md#sum-types) section 1)
CARRIED := TYPE | '(' NAME ':' TYPE (',' NAME ':' TYPE)* ')'   # what a tag carries, its positions with names or without ([Sum types, case and type definitions](sums.md#fields) section 8)
ATYPE   := TYPE                            # type parameters of a foreign type ([Values, types and pipelines](pipeline.md#foreign) section 4): not a type A->B; function types are written in parentheses
```

<details>
<summary>Details</summary>

**Attributes**

- `def`: only one of `@inline`, `@junction`, `@convert` ([Function definitions](functions.md#junction-defs) section 10). `@prefix` only on a `def` whose name is an operator name, and it may go with `@inline` ([Function definitions](functions.md#def) section 1). `@export` only with `@junction` or `@convert` ([Function definitions](functions.md#junction-defs) section 10).
- `extern`: `@pure`, `@prefix` and `@rust PATH`; `@rust PATH` is required when the name is no Rust name, as an operator name is. `@tail`, `@closure`, `@mut` or `@rust RTYPE` (a Rust type: a Rust path with its type arguments, `&RTYPE`, `[RTYPE]` or `dyn PATH`) may be written before a parameter ([The standard library (std)](std.md#declarations) section 1, [The standard library (std)](std.md#rust-paths)).
- `foreign` may also write `@rust PATH`, and a registered source may also write one item `(rust MODULE)`.
- `type`: `@derive TRAIT` ([Traits and impls](traits.md#derive) section 8), `@default F` ([Sum types, case and type definitions](sums.md#type-definitions) sections 2 and 7); in a registered source also `@written "PATTERN"` (section 4), `@rust Option` and `@rust Result` ([Sum types, case and type definitions](sums.md#type-definitions) section 2).
- `foreign`: `@written "PATTERN"` (section 4) and `@clone`.

**No limit on nesting**

- Program text has no limit on nesting depth: however many levels of parentheses, operators, calls, pipelines, tuples and types are nested, reading, checking, compiling and running it never overflows the stack because of that.
- Only the depth of nested calls at runtime has a limit ([Function definitions](functions.md#redefinition-recursion) section 6).
- Values built at runtime are the same: however deep the values built level by level by recursive sum types (lists, tuples, trees) are nested, writing, comparing, taking apart, dropping and converting them to Python values never overflows the stack because of that, and neither do programs compiled to Rust.

</details>

<a id="types"></a>
## 4. How types are written

Each kind of type has one written form; type variables are written only in a few places.

| Written | Type |
|---|---|
| `num`, `text`, ... | `FOREIGN`: a registered foreign type (std's `num` and `text`, and those registered by hosts) |
| `(table num text)` | a foreign type with type parameters, `(FOREIGN A ...)` ([Values, types and pipelines](pipeline.md#foreign) section 4) |
| `maybe`, `(maybe num)` | `DEFINED`: a type definition (the `maybe` defined by `(type (maybe a) <nothing \| just: a>)`); one with parameters is written like a foreign type |
| `[X]` | a list: std's notation of the foreign type `array` of module `std.list`; `(array X)` can also be written ([Values, types and pipelines](pipeline.md#foreign) section 4) |
| `X?` | `X` or none: std's notation of the type definition `(opt X)` of module `std.opt` ([Values, types and pipelines](pipeline.md#opt) section 3) |
| `A->B->C` | a function of two parameters; a function result needs parentheses: `A->(B->C)` |
| `_` | a part the check infers, in the type of a name a program binds (below) |

- The type of a name, a parameter or a variable, can be any type a program can write: `x:text?`, `k:num?`, `f:num->num?`.
- A program writes no type variables except in the head of a type definition, the head and method signatures of a trait, and the head of an `impl`: inference gives polymorphic signatures and their constraints ([Function definitions](functions.md#params) section 2).

<a id="inferred-parts"></a>
**A part the check infers: `_`**

In the type of a name a program binds, `_` stands for a part that is not written: the check infers it, as it infers a type that is not written at all.

- The places are the parameters of a `def` (`g:_->_`), variables (`f:_->num = inc`, `l:[_] = xs`), and the names of `(h:_->_, k) = fs` and of a branch of `case` (`(cons (x, next:_->_))`) ([Variables and scope](variables.md#typed-names) section 8).
- `_` can stand for any part: `_->num`, `_->_->_`, `[_]`, `(num, _)`, `(list _)`, `_?`; and for the whole type, `x:_`.
- Each `_` is a part of its own: `_->_` ties its two parts no more than `a->b` does. In a polymorphic `def` a part may come out as a type variable, which a program cannot write: `_` is how a name that holds a function of such a type is bound.
- **How a name is read depends only on what is written**, never on what is inferred: `f:_->_` is a function of one parameter, `x:_` a value.

```tenon
(def (ap g:_->_ x:_) (g x))                                    # (ap g:a->b x:a) b
(def (first_of l:[_]) (index 0 l))                             # (first_of l:[a]) a?
f:_->num = (id + 1)                                            # f is num->num
(type (lz a) <nil | cons: (a, num->(lz a))>)
(def (rest_of l) (case nil nil (cons (_, next:_->_)) (next 0) l))   # (rest_of l:(lz a)) (lz a)
```

**Notations**

A notation is how a type of a registered source is written besides its name: std's `[X]` is `(array X)` and `X?` is `(opt X)`. The core knows no notation of its own; `->`, tuples `(A, B)` and sums `<...>` are the only forms it reads itself.

- A registered source declares one on the type's own item, a foreign type or a type definition: `(foreign @written "[_]" @clone @rust tenon_std::List<$a> (array a) obj)`, `(type @written "_?" @rust Option @default else (opt a) <none | some: a>)`. A type has at most one.
- The pattern is a string. Each hole `_` stands for one type parameter, the holes left to right for the parameters in the order the item writes them; there are as many holes as parameters.
- Its other parts are runs of the symbols `! $ % & * + - / ? ^ ~` and the delimiters `[ ] { }`. No letters or digits (so nothing clashes with names or literal suffixes), and none of `-> , | < > : = @ .`, which types write.
- Two shapes, and no other (no prefix or infix notations):
  - **closed**: an opening delimiter `[` or `{` first, its closing `]` or `}` last, and between them holes and runs of symbols, two runs never side by side (`"[_]"`, `"{_ ^ _}"`). It is a type of its own, like a name.
  - **postfix**: a hole and one run of symbols (`"_?"`). It follows a type written before it and binds tighter than `->`: `num?->num` is `(num?)->num`. It may repeat: `a??` is `(a?)?`.
- Notations hold in type positions only; in an expression the same symbols are operators.
- They hold for the whole install, not by module: `[X]` writes std's list whether or not a program imports `list`, and a program cannot declare one.

**Reading and printing**

- A closed notation is read as its opening delimiter, then types and runs of symbols up to its closing delimiter, and the whole is matched against the closed notations: `{num ^ text}` reads only where some notation is `"{_ ^ _}"`.
- After a type, a run of symbols that starts with a postfix notation's symbols takes them (`a?->b`: `?`, then `->`).
- A type with a notation prints by it, its holes filled with its arguments printed: `(opt num)` prints `num?`, `(array (opt num))` prints `[num?]`. A function type in a postfix notation's hole is printed in parentheses: `(num->num)?`.
- The printed form reads back as the same type; install checks it for every notation, with type variables, function types and every notation's type in its holes.
- Error messages list the notations among the known types with their holes written `X`, `Y`, ...: `..., X?, [X], (A, B) and A->B`.

<details>
<summary>Details</summary>

**Type variables**

- A name's meaning is decided by what defines it, never by its spelling. In a type position, a name that names a visible type (a foreign type, or a type definition or trait of this module or an opened one) is that type.
- Type variables, `@pure` and `where` are written only in `extern` declarations of registered sources ([The standard library (std)](std.md#declarations) section 1). There, and in the head of an `impl`, any other name without a module is a type variable of that item, whatever its spelling: `a`, `elem`, `key2`. Where no type variable may be written (the types a program writes), such a name is an `unknown type`.
- The head of a type definition, a trait or a foreign type declares its parameters: distinct names without a module, of any spelling (`(type (pair first second) ...)`). Within the item a parameter is that parameter, also where its name names a visible type elsewhere; the body and method signatures name no other type variables.
- A foreign type is visible only where its module is ([Values, types and pipelines](pipeline.md#foreign) section 4): after a host registers `(foreign a obj)` in a module std's sources do not open, `a` in std's declarations is still a type variable.
- Signatures print their type variables as `a` to `z`, then `a1` to `z1`, `a2`, ..., skipping the names of the types visible where they are printed, so every printed signature reads back. This is only how the printer picks new names; reading follows the rule above.
- The parameters written in the head of a type definition, a trait or an `impl` mean something only within that item ([Sum types, case and type definitions](sums.md#type-definitions) section 2, [Traits and impls](traits.md)).

**What `_` comes out as**

- Signatures, `:t` and errors write the type inferred. A printed `def` or binding writes `_` as written, since its body is read by that.
- A type has the parameters written, whatever a `_` comes out as ([Function definitions](functions.md#function-values) section 8): `f:num->_` has one parameter, and where its result is a function it is a `num->(num->num)`; `(f 1)` is a whole call that gives that function. A function of two parameters is written `f:num->_->_`.
- The parameter `x:_` is the value the argument gives, wherever it is written. Alone where a function is taken it is the function that always gives that value, where a parameter with no written type is the function taken ([Function definitions](functions.md#function-params) section 2.2). It holds a function value where its type comes out as a function type (`(def (f x:_) h:num->num->num = x |> (h 3 4))` is `(f x:num->num->num) num`), and is not called itself: `(x 1)` is an error. The variable `x:_ = ...` is likewise as a variable with no type written: where its type comes out as a function type it is an error ([Variables and scope](variables.md#locals) section 5).
- An argument for a parameter written with `_` is read by the type inferred, as for a parameter with no written type ([Function definitions](functions.md#function-params) section 2.2).
- A part nothing decides is reported as the type of a name without a written type is: where that type is needed.
- A definition that others rely on writes the whole type: `(type ...)`, `(foreign ...)`, `extern`, `trait`, the head of an `impl` and `(literal ...)` take no `_`. The `def`s of an `impl` are `def`s, and take it.
- In place of a name `_` still binds nothing, and takes no type: `(a, _:_) = t` is an error ([Tuples](tuples.md#binding) section 3).

**Errors**

- `_ in a type is a part the check infers, written for a parameter of a def or a variable; a definition writes the whole type` (`(type (t a) <x: _>)`)
- `unknown type bogus of parameter x; known: num f64 u8 u16 u32 u64 i8 i16 i32 f32 text, X?, [X], (A, B) and A->B`: the foreign types seen there are listed as registered; after std's `num f64 u8 u16 u32 u64 i8 i16 i32 f32 text` come those registered by the host, with parameters written as `(table k v)`; then the notations in the order of the sources
- `unknown type {num} of parameter x; known: ...`: delimiters and symbols that no notation writes
- `expected } after a type, found ]`: a closed notation ends with its own closing delimiter

**Errors of install** (a registered source's notations, read before any signature)

| Case | Error |
|---|---|
| The pattern has another shape | `w: @written "!_": a notation is closed, between [ ] or { } as in "[_]", or postfix, a hole and symbols as in "_?"` |
| Letters or digits | `w: @written "[a]": a notation writes holes _ and symbols, no names or digits` |
| A symbol types write | `w: @written "[_ : _]": : is written by types; a notation's symbols are among ! $ % & * + - / ? ^ ~` |
| A hole count other than the parameters' | `w: @written "[_]": it has 1 holes _ for 2 type parameters, one hole each` |
| Two runs of symbols side by side | `w: @written "[_ * - _]": two runs of symbols stand side by side; write them as one` |
| An opening delimiter not first, a closing one not last | `w: @written "_[_]": [ opens a notation, written first`, `w: @written "[_]_": ] closes a notation, written last` |
| Another character | `w: @written "[(_)]": ( is no part of a notation; it writes holes _, symbols and the delimiters [ ] { }` |
| `@written` twice on one item | `a type has @written once` |
| Two types with one notation | `@written "[_]" is declared on array and on boxed: one type has it` |
| A postfix notation's symbols start another's, or the symbols after a hole of a closed one | `the notations "_?" of opt and "_??" of maybe start alike: ? is read where ?? is written` |
| A printed form that does not read back | `NAME: @written "PATTERN": SHOWN reads back as OTHER`, `NAME: @written "PATTERN": SHOWN does not read back: ERROR` |
| A type definition's body writes its own notation | `NAME: the body of a type with a notation does not write it by "PATTERN"` |
| A program writes `@written` | `maybe: @written is declared by a registered source` |


</details>

<a id="precedence"></a>
## 5. Three levels, steps and expressions

How source splits into steps, calls and operator expressions depends only on what is written, by three fixed levels.

- From loosest to tightest there are three levels, depending only on what is written, and fixed in the language:
  1. `|>`: separates the steps in the parentheses it is in;
  2. items written side by side: a function and its arguments (`(index 0 l)`, `(union a b)`);
  3. operator expressions: several operands and operators written as a run (`n * 3/4 + 1`, `!c`). Within this level, what binds first is given by the visible `(infix ...)` and `(prefix ...)` declarations, levels 0–9, larger is tighter (section 7).
- std's levels: `||` 1, `&&` 2, `!` 3, comparisons 4, `+ -` 5, `* / %` 6, prefix `-` 7 ([The standard library (std)](std.md#num) section 5).
- Declarations only set levels within the third level and cannot change the relation of the three levels. So how a piece of source splits into steps, and which call each step is, does not change with the modules opened:
  ```text
  (union a b |> c)    # (union a b) |> c
  (filter id > 2)     # (filter (id > 2))
  (index n - 1 l)     # (index (n - 1) l)
  keep = n |> p       # (keep = n) |> p: the right side of = is one item
  ```
- Infix or prefix depends only on position and whitespace, not on declarations: between two operands, with whitespace on both sides or on neither, it is infix (`a + b`, `a+b`); right next to the operand after it, it is prefix (`-b`, `a * -b`); whitespace on one side only (`a- b`, `(- 1)`) is an error.
- A negative number after another item of a call is written in parentheses: `(f 2 (-1))`, `(print (-1.5))`.
- A pipeline used as an argument needs parentheses when it contains `|>`: `(union (a |> b) c)`, `(filter (a |> b))`.

<details>
<summary>Examples</summary>

Each line run on its own:

```tenon
(print 1 + 2 * 3)    # writes 7
(print 7 - 2 - 1)    # writes 4
(print !1 < 2)       # writes 0: !(1 < 2)
(print (!1) < 2)     # writes 1
(print 1 !0)         # writes 1 1
(print 1 -1)         # error: 1 -1: write 1 - 1 or 1 (-1)
```

</details>

<details>
<summary>Details</summary>

- Unlike Haskell: in Haskell function application binds tighter than operators (`any f > 1` is `(any f) > 1`).

**Infix or prefix**

- An operator is prefix when it is right next to the operand after it, and preceded by whitespace, `(`, `,`, `=`, `|>`, the start, or another operator (`(-b)`, `!(x == y)`).
- Whitespace after a prefix operator (`(- 1)`) is an error.
- Preceded by an operand, with whitespace before and right next to what follows (`a -b`, `(f a -b)`): read as two items side by side, `a` and `(-b)`.
  - When this operator name also has a visible infix declaration, the whitespace is ambiguous and it is an error.
  - The error is the same wherever the two items stand: among the arguments of a call, also past those the function takes (`(f 3 -1)` for `f` of one parameter), in parentheses that start with a value (`(3 -1)`), in a position of a tuple (`(3, 3 -1)`), after the right side of an assignment (`x = 3 -1`) and after a step (`3 -1 |> print`).
  - So only `!`, which has only a prefix declaration, can be written this way: `(filter !(same (main t)))`, `(print 1 !0)`.
  - `(print -1)` also reads `print` as an operand.

**Structure of an operator expression**

An operator expression is first read as a flat run of operands and operators; refinement then settles its structure by the visible declarations:

- `(infix left N S)` is left associative, and its right operand takes only levels greater than N;
- `right` is right associative;
- with `none` both sides take only levels greater than N, and chaining at the same level is an error;
- the operand of `(prefix N S)` takes infix operators of levels greater than N.

```text
!a < b     # !(a < b)
!a && b    # (!a) && b
-a * b     # (-a) * b: std's prefix - is level 7, tighter than every infix
-a < b     # (-a) < b
2 - -1     # 2 - (-1)
```

**Steps and calls**

- Each step of a sequence can be any `step`: function calls, assignments and groups can all be joined.
- An operator expression is a call written infix or prefix, and conditions and numbers are the same thing ([Expressions](expressions.md)).
- What an item is read as depends only on whether the type of the position it goes to is a function type ([Function definitions](functions.md#params) section 2), not on whether a number or text is needed.
- How calls, arguments and steps split depends only on what is written, not on signatures: `|>` always separates the steps in the parentheses it is in, and the items written side by side before `|>` are one call.
- The number of arguments is the number written, and no argument may be left out (`(if c p)` lacks `q` and is a function value).

**Errors**

- `write a - b: an infix operator has space on both sides or neither` (`a- b`)
- `write -1: a prefix operator stands right before its operand` (`(- 1)`); `write a == b: an infix operator stands between its operands` (`(== 1 2)`, `==` declared only infix); `~~ is no operator here: no visible (infix ...) or (prefix ...) declares it` (`(~~ 1 2)`, no declaration seen)
- `a -b: write a - b or a (-b)`; `1 -1: write 1 - 1 or 1 (-1)` (`(print 1 -1)`)
- `1 < 2 < 3: < does not chain; write parentheses`

</details>

<a id="call-or-group"></a>
## 6. Call or group, reserved words and argument counts

`(` followed directly by a function name is a call; otherwise the parentheses are a group.

- `(inc t)` and `(index 0 l)` are calls; `(inc + 1)` is a pipeline in parentheses.
- Parentheses holding only a name are just that name: `(inc)` is `inc` ([Evaluation](evaluation.md#model) section 0).
- The words that start an item (`import`, `def`, `extern`, `foreign`, `rust`, `crate`, `type`, `trait`, `impl`, `infix`, `prefix`, `literal`), and `case`, `where` and `_`, are words of the language: they cannot be `def` names, variable names or parameter names.
- `_` is no name at all: no variable, parameter, function, type, type parameter, tag, trait or method is named `_`, and it is no value. A pattern writes it in place of a name to bind nothing: the branch `_` of `case`, any place in its pattern (`(TAG _)`, `(TAG (a, _))`) and a position of a destructuring binding `(a, _) = t`. In a type it stands for a part the check infers (section 4).
- The name of a builtin function follows name lookup ([Names and modules](modules.md#lookup) section 4): a `def` or global variable of that name is a second one, in the program's own module, which hides the builtin function where it is written without a module; a parameter or local variable may take the name too, and hides it where it is visible.
- Functions with operator names are written only infix or prefix, not called by name (`(+ 1 2)` is an error), and are not function values alone.

<details>
<summary>Details</summary>

**Reserved words**

- `literal` is kept for binding literals (section 8).
- `(WORD ...)` at the start of a top-level item is read as the item of that word, whatever follows: `(import 3)` is an `import` written wrong.
- `left`, `right`, `none` are recognized only by position in declaration items and are not reserved (`none` is still the tag of `opt`).

**Argument counts**

- When a function is written alone in step position, or with parameters left out, a junction fills in the missing parameters; with no previous step's output it is a function value of the remaining parameters, and when no junction fits it is an error ([Evaluation](evaluation.md#bare-names) section 4, section 8).
- Too many arguments are reported by count, and the message says the last argument may be given by `|>`:
  ```tenon
  (def (inc n:num) n + 1)
  (inc 2 x)     # error: inc takes 1 argument; |> gives the last: (inc n:num) num
  ```
- The count is written `N arguments` (a parameter written `...` takes any number, so it is never too many); when the last parameter is a tuple or a function, the message has no second half.
- Calls of builtin functions and of `def` report alike; when an argument itself is wrong, only that argument's error is reported.

**Errors**

- `inc takes 1 argument; |> gives the last: (inc n:num) num`
- `f takes 2 arguments: (f x:num t:(num, num)) num`
- `def (case x): case is a word of the language`; `def (f type): parameter type is a word of the language`; `literal = 3: literal is a word of the language, not a variable`; `trait is a word of the language and cannot be assigned`
- `_ is a word of the language, which a pattern writes to bind nothing, and no value` (`(print _)`); `expected a type name, found _, a word of the language, which is no name` (`(type _ <a | b>)`), and the same for the other names an item defines

</details>

<a id="fixity"></a>
## 7. Operator declarations

Declaration items set the associativity and level of operator names.

```text
(infix left|right|none N SYM ...)    # N is one digit 0–9; SYM is an operator name of this module
(prefix N SYM ...)
```

- It sets the associativity and level of operator names (section 5); both registered sources and programs can write it.
- It makes the functions of this module with that name operators: a function with an operator name (`def`, `extern`, a trait method) needs its module's declaration, written before it, and its kind gives the function's shape (below).
- An operator written infix needs a visible infix declaration and a visible infix function of the same name; likewise for prefix.
- A declaration applies to the module it is written in and to sources that open that module.
- It **is in effect only after it is written**: in its own module, by the item's position in the source text; the declarations of an opened module are visible from the `import` item on (for the modules a program opens without an import, from its start).

<details>
<summary>Examples</summary>

```tenon
(infix left 5 ~~)
(def (~~ a b) a - b)
(print 10 ~~ 3 ~~ 2)     # writes 5: (10 ~~ 3) ~~ 2
(infix right 5 ^^)
(def (^^ a b) a - b)
(print 10 ^^ 3 ^^ 2)     # writes 9: 10 ^^ (3 ^^ 2)
(prefix 7 ~~)
(def @prefix (~~ a) a + 100)
(print (~~1 ~~ 1))       # writes 100: (~~1) ~~ 1
```

Without the declaration, `(def (~~ a b) a - b)` is the error `def (~~ a b): no (infix ...) of module program declares ~~ before it; a function with an operator name needs one`.

</details>

<details>
<summary>Details</summary>

**What a declaration does**

- A function whose name is an operator name (`def`, `extern`, a trait method) is an operator by a declaration of its module: one without `@prefix` by an `(infix ...)` and takes exactly two operands, one with `@prefix` by a `(prefix ...)` and takes exactly one ([Function definitions](functions.md#def) section 1). Without that declaration the definition is an error.
- The declaration is the module's own, in effect where the function is defined: in the module itself, written before the definition; for a definition of another module's function (`(def (m.+. a b) ...)`), that module's. A declaration of another module seen here declares only that module's operators.
- So a module that sees `num`'s `+` cannot define its own `+`: its declaration would be a second visible one (below). An operator name without a module is never ambiguous.
- The `def`s of an `impl` take their shape from the trait's methods and need no declaration of their own.

**Where it applies**

- In its own module the position counts, not reading order: a `def` written before the declaration does not see it in its body, even when dependency analysis reads it later.
- An imported module is read in full before it is opened, so all its own declarations are visible.
- The body of an `@inline` is read in the module that defines it and not read again when expanded, so it follows the declarations at the definition.
- An operator written `M.SYM` (`a toy.+. b`) follows the declarations of module `M`; `M` only needs to be read in, not opened.
- The `SYM` in a declaration item has no module.

**Duplicates**

- More than one visible declaration of the same kind (infix or prefix) for the same symbol in one source is an error, reported on the item where the second becomes visible (a declaration item or `import`).
- One declaration in each of two opened modules counts too.

**Printing**

- Printing adds parentheses by the declarations visible where it prints (by those of the function's module when none are found).
- `:browse` of `tenon repl` lists each module's declaration items in source order ([Interactive sessions](repl.md)).

**Errors**

- `def (~~ a b): no (infix ...) of module program declares ~~ before it; a function with an operator name needs one` (`(prefix ...)` for `@prefix`): a definition with an operator name and no declaration; where only the other kind is declared and it takes the operands written, it ends `; it is declared prefix: write @prefix` or `; it is declared infix: write it without @prefix`
- `+. is no infix operator here: no visible (infix ...) declares it` (`prefix` for prefix): no declaration where it is written
- `unknown name +.`: a declaration but no function, by the usual name lookup
- Messages write the function of a prefix operator as `@prefix SYM`, with its module `@prefix M.SYM`: `unknown name @prefix ~~`, `ops has no @prefix <+>: ...`; `:i @prefix ~~` in `tenon repl` names it so too
- `num.!: a declaration names the operators of its own module, without one`
- `+ is declared infix twice here: num (infix left 5) and program (infix left 5)`; a module's own declaration again alike, in a later source text, is the one it has ([Names and modules](modules.md#define-in-module) section 5)
- `~~ is written twice in one declaration`: the same symbol twice in one item

</details>

<a id="literals"></a>
## 8. Binding literals

`(literal ...)` items give numbers, floats, strings and bracket literals their types and values.

```text
(literal integer TYPE)               # the type of integers without a suffix: TYPE's carrier is word
(literal integer SUFFIX MODULE.FN)   # integers with suffix SUFFIX: FN converts, and the type is FN's result type
(literal float TYPE)                 # the type of floats without a suffix: TYPE's carrier is float
(literal float SUFFIX MODULE.FN)     # floats with suffix SUFFIX: FN converts, and the type is FN's result type
(literal string TYPE MODULE.FN)      # strings: FN converts, and FN's result type is TYPE
(literal "[_]" MODULE.EMPTY MODULE.PUSH)   # [a, b, ...]: EMPTY gives the empty value, PUSH puts an element after a value; "{_}" for {a, b, ...}
```

- The core knows only four kinds of literals: numbers and floats (section 1), strings, and bracket literals. Their types and values are given by `(literal ...)` items of a library or program.
- std writes (module `std.num`, [The standard library (std)](std.md#num) section 5, and module `std.io`):
  - `(literal integer num)` and `(literal float f64)`;
  - the suffixes of seven integer types, such as `(literal integer u8 num.u8_literal)`, and `(literal float f32 num.f32_literal)`;
  - `(literal string text io.of_literal)`;
  - `(literal "[_]" list.empty list.push)` (module `std.list`, [The standard library (std)](std.md#list) section 3), so `[1, 2]` is a list; it binds no `"{_}"`.
- The value of a number or float without a suffix is the number of `TYPE` or the `f64` the core reads, used directly without conversion (a compile-time constant).
- **Integers of a signed type**, with a suffix or without: a decimal literal is a number of the type, else a read error; a hexadecimal literal is the bits of the type's width, sign included (`0xff_i8` is -1, `0x100_i8` a read error).
- **The sign**: where the operand of the prefix operator `-` is declared `@signed` for the type of a decimal integer literal written right after it, as std's is for `num i8 i16 i32`, the `-` and the digits are one literal: `-128i8` is written, `128i8` and `-(128i8)` are not. Precedence stays the operator's: an operator that binds tighter takes the digits first.
- **Integers and floats with a suffix, and strings,** are converted by `FN`, a `@pure` `extern` in a registered source with exactly one parameter, marked `@literal` and with no type written: `(extern @pure (of_literal @literal s) text)`.
- `FN` checks the range itself; an error it gives is a read error, written at the literal (`256u8: number too large; u8 literals are at most 255`). `tenon_lang::rt::int_literal` reads digits as std's integer types do.
- The scope of a binding is that of operator declarations (section 7): the module it is written in and the sources that open that module, after it is written.

<details>
<summary>Examples</summary>

With std, each line run on its own:

```tenon
(print 255u8 (-1i8) (-128i8) 0xff_i8)    # writes 255 -1 -128 -1
(print 256u8)           # error: 256u8: number too large; u8 literals are at most 255
(print 128i8)           # error: 128i8: number too large; i8 literals are at most 127
(print 3u7)             # error: unknown literal suffix u7 in 3u7
(print [1, 2] ([] + [3]))   # writes [1, 2] [3]
{1, 2}                  # error: no (literal "{_}" ...) is visible: {1, 2} has no type
```

</details>

<details>
<summary>Details</summary>

**The items**

- `integer`, `float`, `string` are recognized only by position in the item and are not reserved words; `literal` is a reserved word.

**Without a suffix**

- The width and sign of an integer are those of the Rust type of `TYPE` (as the host registers it, [How a host registers](host.md) section 2.1; of a library declared without code, as the Rust path of its `foreign` item names it). A literal the type does not hold is a check error: with `u32`, `0x100000005` is one. The same in process and compiled.
- An integer's type is the `TYPE` of `(literal integer TYPE)`, whose carrier must be `word`.
- A float's type is the `TYPE` of `(literal float TYPE)`, whose carrier must be `float`.

**Suffixes**

- Suffixes of integers and floats are **bound separately**: `(literal integer t M.FN)` binds only `3_t`, and `(literal float t M.FN)` only `1.5_t`.

**The converting function**

- `FN` is written as a full name `MODULE.FN`.
- The host's function takes `&str`:
  - for a number, the digits without the suffix and `_`, as written (`"123"`, `"0xff"`, `"2.0e-3"`), after a `-` where the sign is part of the literal (`"-128"`); there is no range limit as for numbers without a suffix, so `99999999999999999999s` can be read too;
  - for a string, its text: escapes read, or the lines of one in three quotes without their indentation.
- A string's `FN` must give `TYPE`.
- A literal has one type, so `FN`'s result has no type variables: a name there that names no type is an error.
- A program cannot call a function with an `@literal` parameter, so the text of a literal cannot be written in a program.

**Range checks**

- The check calls `FN` once when it reads a number with a suffix, when the library's code is installed (a library declared without code is not called).
- The core writes the literal, `: `, then `FN`'s message. So `FN`'s message gives only the reason and does not repeat the number.
- A string's `FN` is not called at read time.

**When conversion happens**

- When the program starts, before any step, every literal of the program (with the libraries it reads in) that is an integer or float with a suffix, or a string, is converted once and stored, in the order first read. The same text and function are converted only once.
- Reading a literal takes the stored value.
- If one conversion fails, the program ends at the start with that error, even if the code holding that literal would never run. An error not checked at read time (because there was no code then) is thus a runtime error.
- Each item of `tenon repl` converts the same way when it starts.
- The check only checks types and runs no host code, so a library declared without code can still be checked and compiled to Rust.

**Scope**

- In its own module a binding is in effect by the item's position in the source text; for an opened module from the `import` item on.
- The body of an `@inline` follows the bindings at the definition.
- `:browse` of `tenon repl` lists each module's `(literal ...)` items among its declaration items, in source order.

**Bracket literals**

- `[a, b, c]` is the value `(PUSH c (PUSH b (PUSH a EMPTY)))` of the `(literal "[_]" EMPTY PUSH)` item seen where it is written, its elements evaluated in order; `[]` is `EMPTY`. `{a, b, c}` is the same with the `"{_}"` item. Every pair is read by the same rules; the core knows the type of none.
- `EMPTY` and `PUSH` are `extern`s, written `MODULE.FN`. `EMPTY` has no parameters and gives the empty value of a type `T`; `PUSH` is `(PUSH x:E l:T) T`, its element `E` a type variable of `T`: std's `(push x:a l:[a]) [a]`. The constraints they have are needed as at any call.
- The elements are read as the positions of a tuple ([Tuples](tuples.md#syntax) section 1, [Evaluation](evaluation.md#tuples) section 7), all of the one type `E`:
  - each is one item, read as the right side of an assignment; a pipeline needs parentheses: `[(x |> f), 1]`;
  - a function written alone is filled by the previous step's value, the same for every element: `3 |> [inc, dbl]` gives `[4, 6]`; where that value is a list, each element runs on it through a junction, so `[inc, dbl]` on `[1, 2]` gives `[[2, 3], [2, 4]]`;
  - where a `T` is taken (an argument, a variable with its type written, a position of a tuple type, ...), each element is a place of the `E` of that `T`, as a position of a tuple is: it goes there as it is or through one `@convert` ([Evaluation](evaluation.md#convert) section 3.3), and where `E` is a function type it is read as a function is at such a place. With the conversions of [Evaluation](evaluation.md#choosing) section 3.2, `x:[num?] = [1, none]` holds `[1, none]` of type `[num?]`;
  - where nothing gives `T`, the elements tell `E` together, by the rules of [Evaluation](evaluation.md#pending-types) section 3.5: `(def (pair x) [x, 1])` is `(pair x:num) [num]`.
- A value given some other way is one value: after `xs = [1]`, `xs` given where a `[num?]` is taken is an error, as for tuples.
- `:show` and messages write a bracket literal as it is written.
- A program may write a `(literal "{_}" ...)` item of its own, with `extern`s of the modules it reads.

**Errors in the items**

- `expected (literal integer TYPE), (literal integer SUFFIX MODULE.FN), (literal float TYPE), (literal float SUFFIX MODULE.FN), (literal string TYPE MODULE.FN) or (literal "[_]" MODULE.EMPTY MODULE.PUSH), found (literal real f64)`: any other form
- `(literal integer text): text is not carried by word, as integer literals without a suffix are`
- `(literal float num): num is not carried by float, as float literals without a suffix are`
- `of_literal: the function that converts literals is written MODULE.FN` (`(literal integer w of_literal)`)
- `(literal integer w io.print): io.print converts no literals: a function that does is a @pure extern with one @literal parameter`
- `(literal string num io.of_literal): io.of_literal gives text, not num`
- `units.tn:4:35: metres: unknown type lenght: the type of a literal has no type variables; did you mean length?`
- `of_literal converts literals; a program does not call it`: when name lookup finds such a function
- `(literal "[_ ^ _]" ...): a bracket literal is written "[_]" or "{_}"`
- `push: the functions that build a bracket literal are written MODULE.FN`
- `(literal "{_}" list.empty list.nothing): unknown function list.nothing: the functions of a bracket literal are externs`
- `(literal "{_}" list.one list.push): list.one is (one x:a) [a]: it takes no parameters and gives the empty value`
- `(literal "{_}" list.empty list.concat): list.concat is (concat x:[a] y:[a]) [a]: it takes an element, of a type variable of the value's type, and a value and gives that value with the element after the others, as (push x:a l:[a]) [a]`
- `(literal "{_}" opt.none list.push): opt.none gives a?, where list.push takes and gives [a]`

**Errors at the literal**

These are written at the literal, like the "reported only when used" of name lookup:

- `3: integer literals are bound twice here: num (literal integer num) and lits2 (literal integer num)`: more than one visible `(literal integer TYPE)` in one source
- `12s: the literal suffix s is bound twice here: toy (literal integer s toy.sym_of) and lits (literal integer s toy.sym_of)`
- `1.5: float literals are bound twice here: num (literal float f64) and floats2 (literal float f64)`; `string literals are bound twice here`
- `(literal integer w num.u16_literal): the literal suffix w is bound again in module program, and differently: before as (literal integer w num.u8_literal)`: a later source text of a module binds a kind of literal again otherwise; bound again alike, the item is the one it has ([Names and modules](modules.md#define-in-module) section 5)
- `unknown literal suffix u7 in 3u7`: a suffix with no visible binding; also `unknown literal suffix t in 1.5_t` when only the integer form binds `t`
- `no (literal integer ...) is visible: 3 has no type`; likewise `no (literal float ...) is visible: 1.5 has no type`, `no (literal string ...) is visible: "abc" has no type`, `no (literal "{_}" ...) is visible: {1, 2} has no type`
- `[1]: "[_]" literals are bound twice here: list (literal "[_]" list.empty list.push) and program (literal "[_]" list.empty list.push)`
- `element 1 of [...] is a text, where element 0 makes it a [num]`: `[1, "a"]`, where nothing else gives the element type
- `element 0 of [...] takes [num?]; 1 gives num`: `x:[[num?]] = [1]`, which takes two conversions
- `an element of [...] is a value, not an assignment: x = ...`; `an element of [...] is one value or step: write a pipeline in parentheses, as in [(1 |> ...), 1]`
- `expected , or ] in [...], found 2`: `[1 2]`

</details>
