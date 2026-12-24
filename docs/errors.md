# Checks and warnings

The catalog of every error and warning; each entry links to the document that holds the rule behind it.

See also: [Evaluation](evaluation.md); [Variables and scope](variables.md); [Function definitions](functions.md); [Traits and impls](traits.md); [Sum types, case and type definitions](sums.md).

**Setup of the examples**: every example in this file runs after the set of junction definitions of [Evaluation](evaluation.md#choosing) section 3.2 and these lines:

```tenon setup
(def @junction (apply step x) (step x))                       # (apply step:a->b x:a) b
(def @junction (map step l) (list.map step l))                # (map step:a->b l:[a]) [b]
(def @junction (each step l) (list.flat_map step l))          # (each step:a->[b] l:[a]) [b]
(def @junction (keep_some step l) (list.filter_map step l))   # (keep_some step:a->b? l:[a]) [b]
(def @convert (some x) (opt.some x))                          # (some x:a) a?
(def @convert (one x) (list.one x))                           # (one x:a) [a]
(def (inc n:num) n + 1)
l = [1, 2]                                      # [1, 2]
keep = 2
s = "y"
o = (list.index 5 l)                            # num?, none
(type t <a: num>)                               # a type definition with no eq, ord, show
(def (add k:num n:num) n + k)
(def (two k:num) k)
(def (under k:num n:num) n <= k)
(def (lbl n:text x:num) x)
(def (say x:num) (print "v" x))
(def (ap f:(num->num)->num) 0)
(def (f1 x:num p:[num]->[num] g:[num]) g |> p)
(def (f2 g:[num]) g)
```

<a id="positions"></a>
## 0. Where an error is

An error with a place in the source is written as one line, `PATH:LINE:COL: MESSAGE` (`prog.tn:3:6: unknown name sqrr; did you mean sqr?`); one with no place, such as a file that cannot be read, an error of installing the libraries that is about no item of a source, or a wrong command line, as `MESSAGE` alone. No word such as `error:` comes before it.

- Read errors, check errors and runtime failures (section 2) all have a place, in the program's own text, in a file it imports or in a library's registered source it imports; a program compiled to Rust gives a place only to a failure of a function declared `@at`, such as `assert` (section 2). So has an error `install` and `check` find in a registered source, at the item that has the mistake, not at one that uses it: an unknown type in a `(type ...)` item is at that name there (`lib/w.tn:2:18: unknown type nope in (type t <b | c: [nope]>); ...`), whether and wherever an `extern` takes the type.
- `LINE` and `COL` count from 1. `COL` counts characters, not bytes: `数` is one column.
- The place is where the thing the message is about starts: the token the reader rejects; the name, parameter, attribute, argument, pattern, type, variable read, expression or step the check rejects (`prog.tn:1:9: def (f _): parameter _ is a word of the language`, at the `_`); the whole item only where the message is about all of it, such as a name defined twice or items that use each other; the call that failed. A message that writes the item or step around the part first (`def (f _): ...`, `x = (1 + _): ...`) is still at the part.
- In a binding, an error about a value a variable cannot hold is at that value where the right side writes it (`(h, k) = (f, 2)` at the `f`, `x = 1 |> x = "a"` at the `"a"`), else at the variable in the pattern (`(h, k) = t` at the `h`); one about a pattern inside a pattern that its value does not fit (`((a, b), c) = (1, 2)`) at that inner pattern; one about the type written for a variable that already holds another at the variable. A top-level variable whose value it cannot hold (`f = sq`, a function value) is at the value. An assignment in parentheses is where its name or pattern starts, not at the `(`.
- A call that needs an impl the type of what it is given lacks is at the function's name (`(num "3")` at the `num`), a tag given too few fields at the tag; an operator expression, in parentheses or not, starts where its first operand does.
- `PATH` is the path of the file as given or found: the program's file as written on the command line, an imported file as the program's directory and the module's path give it (`lib/util.tn`), and a library's registered source the path its module's name gives, `std/list.tn` for `std.list` and `toy.tn` for `toy`, also where the library reads it from a file: no path of the machine. Separators are `/` on every platform, Windows too (`C:/work/prog.tn`). An import cycle names its files the same way. A text that is no file is named by where it comes from: `<-e>` for `tenon -e SOURCE`, `<stdin>` for `tenon -`, `<repl>` for each item `tenon repl` reads, whose lines count from the item's first (a `:{` ... `:}` block is one item), and `<source>` for a text a host gives without a name ([How a host registers](host.md#running) section 6).
- A message that names a second place writes it in full: `k is already defined at prog.tn:1:1: a source text defines a name once`, `f is defined at prog.tn:2:1 as (f x:num) num; a later definition replaces it only with the same signature, not ...`.
- Quoted source in a message stays as written: `prog.tn:4:5: k = "five": k holds num, so it cannot be bound to text: "five" gives text`.

<a id="check-errors"></a>
## 1. Check errors

The check runs after the program is read; on an error it rejects the whole program.

- Only the first error is reported; within one source, errors come in reading order, after that of a name defined twice in it (section 1.1).
- The items after the first error are still read, to settle the constraints of signatures, but their errors are not reported ([Traits and impls](traits.md#constraints) section 3).
- Errors and warnings write the head of a `def` with the names of its parameters, `def (f p q)`; with more than 12 parameters, the first 4 and how many there are: `def (f p0 p1 p2 p3 ... (4000 parameters))`. Printed programs and signatures keep the whole head.

<a id="top-level"></a>
### 1.1 Top level and definition order

**Top level**

- The top level reads a local variable that may not be bound: `the program reads variable t where it may be unbound: ...`
- `import` written outside the top level; no registered source or file of the module; an import cycle.
- One source text defines something twice ([Programs](program.md#define-once) section 1.1); the error is at the second definition and gives the place of the first (section 0):
  - a function, a variable, a type or a trait: `k is already defined at prog.tn:1:1: a source text defines a name once`
  - an operator's declaration: `~~ is already declared infix at prog.tn:1:1: a source text declares an operator once`
  - a kind of literal: `integer literals are already bound at prog.tn:1:1: a source text binds a kind of literal once`
  - an `impl`: `(impl (show t)) is already defined at prog.tn:2:1: a source text implements a trait for a type once`
- A definition of the same variable in a later source text holds another kind of value ([Variables and scope](variables.md#top-level-definitions) section 7):
  - a global variable and a top-level function variable swapped: `NAME is defined at PATH:LINE:COL as A; a later definition replaces it only with the same kind of value, not B`
  - a global variable changing type: `s = 3: s holds text, so it cannot be bound to num: 3 gives num`
- The definition of a global variable does not settle its type: `e = empty: empty gives [a]: a variable holds a value of one type, which its definition decides: write e:TYPE = ...`
- Several items on one line: `;` reports `unexpected character ';' in pipeline` ([Lexical structure and syntax](syntax.md#lines) section 2).

**Definition order** ([Variables and scope](variables.md#top-level-definitions) section 7)

These are errors at check time, whether the step reads the name directly or in the body of a function it calls:

- A step reads the name it defines itself: `n = n * 2 reads n, the name it defines` (`m.n = n * 2`, where the module `m` has `n = 2`)
- A step reads a variable whose definition runs after it: a replacing definition runs at the position of the one it replaces, so where a module `m` has `p = 1` and then `q = 2`, `m.p = q * 2` reports `p = q * 2 reads q before it is defined`
- An item that a `@junction` or a `@convert` of the text would fit, but is read before it ([Function definitions](functions.md#redefinition-recursion) section 6):
  - above an `import`, where that one stands below the import or uses something below it: `m = (tl 3) takes @convert one, which is defined below the import at prog.tn:4:1: write that import before this item` (also `which uses what is defined below the import at ...` and `which uses n before it is defined: define n before this item`). For one of the imported module: `m = (tl 3) takes a @junction or a @convert of the import at prog.tn:3:1: write that import before this item`. Where one above fits the definition of a variable too, but gives another type: `m = (3 |> inc) is read before @junction wrap, which is defined below the import at ...`
  - used by the body of another one above that: `def (h x) takes @convert one, which is read after @convert some, which uses this item: define it above @convert some`
- An item that the body of a `@junction` or a `@convert` uses and that takes another one than the rest of the text would: `def (h) takes @convert one where @convert two fits too, which uses this item: write the call of a function there instead`; with the reasons above in place of `uses this item` where they are the cause
- A variable never defined is an unknown name: `(print keep2)` reports `unknown name keep2; did you mean keep?`
- Two items that use each other through a global variable, as `x = (f 1)` after `(def (f n:num) n + x)`: `this item uses the item at prog.tn:1:1, which uses it: only functions (def without @inline) may use each other` ([Function definitions](functions.md#redefinition-recursion) section 6)

<a id="names"></a>
### 1.2 Names and modules

Unknown or ambiguous names, names written with symbols, and operators without a fitting declaration.

**Unknown names**

- An unknown variable or function, wherever it is written (steps, arguments of calls, the right side of an assignment, arguments of `print`), is an ordinary unknown name: `unknown name bogus`
- When a name seen at that position is a likely typo of it, `; did you mean any?` is added; which names and how near: [Function definitions](functions.md#calls-closures) section 3.
- Names have no symbol characters:
  - `keep-whole` is the expression `keep - whole` and reports `unknown name whole`
  - `keep/half` reports `unknown name half`
- The name a definition or declaration defines, written together with symbols, is not one name: `(def (add+ x:num) x)` reports `a name is letters, digits and _, an operator name only symbols: add+`

**Operators** ([Lexical structure and syntax](syntax.md#precedence) sections 5 and 7)

- An operator name written infix has no visible infix declaration (the same for prefix): `+. is no infix operator here: no visible (infix ...) declares it`
- Whitespace on one side only: `write a - b: an infix operator has space on both sides or neither`
- Whitespace after an operator where an operand starts, by the declarations seen for it: `write -1: a prefix operator stands right before its operand` (a prefix declaration); `write a == b: an infix operator stands between its operands` (only an infix one, as in `(== 1 2)`); `~~ is no operator here: no visible (infix ...) or (prefix ...) declares it` (none)
- `a -b` where `-` also has a visible infix declaration: `a -b: write a - b or a (-b)`, wherever the two items stand (`(3 -1)` too)
- Operators of level `none` chained: `1 < 2 < 3: < does not chain; write parentheses`
- Two visible declarations of the same kind for the same symbol: `+ is declared infix twice here: num (infix left 5) and program (infix left 5)`
  - Reported on the declaration item or `import` where the second becomes visible.
- A declaration item written wrong: `expected (infix left|right|none N SYM ...) or (prefix N SYM ...), N a digit 0-9, found up`
- The same symbol written twice in one item; a symbol with a module.

**Modules** ([Names and modules](modules.md#import) sections 3, 4 and 5)

- An ambiguous name: this module does not have it, and several open modules do, not all of them functions the types choose among ([Evaluation](evaluation.md#by-types) section 3.7).
- A name of several functions that the types do not choose among: none fits (`fits none of its functions here`), several do (`the types do not tell which`), or one has a parameter with no written type, or some give no value and others give one.
- A name with a module where no module read in is named so, where none of them has the name, or where several have it and the types do not choose ([Names and modules](modules.md#lookup) section 4).
- Creating a new name in another module.
- A local name with `.`.
- An import without a module name, or with one whose parts are not all names; a registered source and a file, or a file and the program, under one module name; a registered source's file under another name.

<a id="wording"></a>
### 1.3 How errors speak of values

Errors speak of values by the names of their types; no type gets a noun of its own.

| Value | Written as |
|---|---|
| value of a foreign type without parameters | `a NAME`, or `an NAME` where the name starts with a, e, i or o: `a num`, `a text`, `an i32` (`inc takes n:num; here it gets a text`) |
| function | `a function` |
| anything else | its type: `[num]`, `num?`, `(list num)` |

The type of a function without a result (`print`, `assert`, a `def` whose body gives no value) is not one a program writes: wherever an error or a warning writes a type, that type is written `a function without a result`, also as a part of another type. `f:num->num = print` reports `print is a function without a result, which is no value, where f is bound`.

**How a type error reads**

- It writes the place first, then what is written there: `PLACE; E gives G`, or `E is G` where `E` is a name alone.
  - an argument: `inc takes n:num; ...`; `s2 takes y:num? here, for y:a; ...` where the declared type has type variables
  - a position of a tuple: `position 0 of the tuple takes num; ...`; an element of a list written out: `element 0 of [...] takes num?; ...`; a field: `the field balance takes num; ...`; a function variable: `h holds num->num; ...`; an operand: `+ needs a num; ...`
- A variable: `x holds T, so it cannot be bound to G: E gives G`.
- Two operands of one type: `E has operands of two types: A and B`, and for `==` and `!=` `E compares A and B`.
- A step that does not take the value before it: `inc takes n:num; here it gets a text: ` and the signature.
- One value wanted as two types: `x goes where A and where B: write x:TYPE`.

**Hints**

- When the value is an `X?` or of another type of one type argument `X` (a list `[X]`), or a step was fed through a junction that does not apply it whole, and the type or impl the position needs holds for `X` (for a junction: for what the step gives, by the junction's signature), the hint says to write out `X`:
  - `write (else D X)`
  - `write (F X), X one T of it`, `T` the type of the value `F` takes, `one value` where it is not known. It names no function: which function takes out a value is up to the program (`(index 0)` and `(list.index i r)` both do).
- The function name in the first hint is the `@default else` written by the type definition of the value's type ([Sum types, case and type definitions](sums.md#default) section 7); the core does not know the name `else`.
- A type definition without `@default` gives no hint.

<a id="types"></a>
### 1.4 Types

Types are checked against signatures, and the signature is attached to the error.

- The signatures are the `extern` declarations of builtin functions; for signatures of `def`, see [Function definitions](functions.md#result-type) section 5.
- A function call is not read according to what it returns: an error is reported when the type it gives does not fit its position.
- Missing arguments are not an error where no value comes from a step before: that step gives a function value ([Evaluation](evaluation.md#partial) section 8).
- An error in an argument itself is the only error reported, for calls of builtin functions and of `def` alike.
- A step handed a value no junction takes to it is an error at that step (below; [Evaluation](evaluation.md#passing) section 2).

**Arguments**

- A call that gives a list written in an expression: `(if (list.one 1) id id 3)` reports `if takes c:num->num here, for c:a->num; (one 1) gives [num], not a num`
- Too many arguments: `inc takes 1 argument; |> gives the last: (inc n:num) num`
- An argument's type does not fit:
  - `f takes r:[text]; 3 gives num`
  - where the place takes one value of a type without parameters, that is said once more: `inc takes n:num; "a" gives text, not a num`, and a name alone `is` its type: `inc takes n:num; l is [num], not a num`
  - tuples: `position 0 of the tuple takes num; "a" gives text, not a num` (`(f ("a", 1))`, `f` taking `t:(num, num)`)
  - lists written out: `element 0 of [...] takes [num?]; 1 gives num` (`x:[[num?]] = [1]`); where nothing else gives the element type, elements of two types: `element 1 of [...] is a text, where element 0 makes it a [num]` (`[1, "a"]`, [Lexical structure and syntax](syntax.md#literals) section 8)
- A step in a position of function type does not fit ([Tuples](tuples.md#syntax) section 1): `position 0 of the tuple takes num->num; show is a->text`
  - also when what it gives would fit only after a conversion: `position 0 of the tuple takes num->[num]; id is a->a`
- A function value given to a parameter that takes a function value does not fit that function type ([Function definitions](functions.md#function-values) section 8): `ap takes f:(num->num)->num; inc is num->num`; `l |> (filter under)`, where `under` takes two numbers, reports `filter takes c:num->num here, for c:a->num; under is num->num->num`
- What lacks no parameter gives a function that is not the one taken, also where that one's result is a function ([Function definitions](functions.md#three-cases) section 2.2): `if takes q:num->(num->num) here, for q:a->b; (mk 2) gives num->num: for a function that gives it, write (def (NAME x) (mk 2))`
- A parameter without a written type called with another number of arguments than its other use needs ([Function definitions](functions.md#untyped-params) section 2.3): `f is called with 1 argument and goes where num->num->num is taken: write f:TYPE`
- A function of one parameter that gives a function where one of several is taken ([Function definitions](functions.md#function-values) section 8): `t2 takes g:num->num->num; mk is num->(num->num)`; `f holds num->num->num; (if 1 add add) gives a->b: write f:num->(num->num)`
- A call that lacks several parameters, or a function of several alone, where a function of one is taken and nothing tells the type of the value it is given ([Function definitions](functions.md#several-lacking) section 2.2): `ap takes f:a->b; add lacks 2 parameters, and nothing tells whether it is given (num, num) or num: write x:TYPE`
- What is written where a function of one parameter is taken reads the value that function is given, and a step of it that does not take the value is an error ([Function definitions](functions.md#three-cases) section 2.2): `3 |> (print under)` and `3 |> (two add)`, where `under` and `add` take two numbers, report `under takes (k:num, n:num); here it gets a num: (under k:num n:num) num` and `add takes (k:num, n:num); here it gets a num: ...`
- The type a pipeline gives does not fit its position:
  - the argument of value parameter `i:num`: `(list.index (l |> (union id)) l)` reports `index takes i:num; (l |> (union id)) gives [num], not a num`
  - a redefined function body ends with a number while the earlier one gives text: `the body gives num, where its definition before gives text`
- One value given to two places that need different types:
  - when writing the type solves it: `g goes where inc takes n:num and where twice takes g:[num]: write g:TYPE`
  - where the type to write has type variables, the hint writes them `_` ([Evaluation](evaluation.md#pending-types) section 3.5): `... write t:TYPE, as in t:(tree _), with _ for a part the check infers`; so do the hints for a parameter called with another number of arguments
  - when no type fits both, it asks for none: `(def (f r) (lbl r (inc r)))`, where the first parameter of `lbl` is text, reports `r goes where lbl takes n:text and where inc takes n:num`
- The value bound by taking apart is not a tuple, or the number of names differs from the number of positions ([Tuples](tuples.md#reading) sections 2 and 3).

**Junctions**

- No unique definition can be chosen at a junction ([Evaluation](evaluation.md#choosing) section 3.2): `id gets [num] by @junction apply and @junction map alike: write (id X), X the whole [num]`
- Several `@convert` as near are equally specific: `@convert A and B each turn G into P: keep one`
- A value of another type at a place declared a type variable, which takes no `@convert` ([Evaluation](evaluation.md#convert) section 3.3): `s2 takes y:num? here, for y:a; 1 gives num: write a value of type num?`
- No junction hands over a value that all the calls in an expression take ([Evaluation](evaluation.md#reading-expressions) section 3.4): `in pair + inc: pair takes (num, num), inc takes num; here it gets (num, num), which no @junction makes a value that goes to all of them`
- Nothing tells the type of a parameter, and an argument of it can be read in two ways ([Evaluation](evaluation.md#pending-types) section 3.5): `(def (h p) 5 |> (p inc))` reports `def (h p): nothing tells whether p takes a value or a function, and inc is read in another way for each: write p:TYPE`; where `p` takes a function either way, as in `(def (h p) (p (p inc)))`, `def (h p): p takes a function, and nothing tells whether (p inc) is that function or what it gives: write p:TYPE`
- Only what is written in an argument tells a type that its reading hangs on (the same section): after `(def (tk2 g:(num->num)->(num->num)) (g inc) |> 0)`, `(def (h p:(num->num)->num q) (p ((q inc) |> w = (tk2 q) |> id)))` reports `def (h p q): nothing outside ((q inc) |> w = (tk2 q) |> id) tells the type of q, which says how it is read: write q:TYPE`; which parameter it names, and when the error found is said instead, is in that section
- The types found for the parameters, all written together, would change how the body is read ([Function definitions](functions.md#untyped-params) section 2.3):
  - a parameter read as a value is a function: `(def (f p g) g |> p |> (print p))` reports `p is a->b by its other uses, and with that type written it would be called here on the value before it: write p:_->_ for that, or give p where a function is taken, for the one it holds`; after `(def (tk g:num->num) (g 1))`, `(def @inline (z x) x |> tk)` reports `x is num->num by its other uses, and with that type written it would be called here on the value at the call: write x:num->num for that, or x:_ for the function it holds`
  - an argument would be the body of a function: after `(def (kk g) g)`, `(def (z p n) (p (kk n)) + (n 1))` reports `with n:num->_ written, the type found for it, p takes a function, and nothing tells whether (kk n) is that function or what it gives: write p:TYPE and n:num->_`
  - the value at the call would be read: `(def @inline (z x g) (case (some v) xs none (list.map (ap id 5) (union g x)) (g (g (id)))))` after `(def (ap f x) (f x))` and `xs = (list.one 1)` reports `with g:[_->_]->[_->_] written, the type found for it, id reads the value at the call: write it`; an argument whose call reads the value at the call only once its parameter is written to take a list, as `mk` in `(def @inline (z x) (x mk) |> (x empty))` after `(def (mk n:num) (add n))`, reports `with x:[num->(num->num)]->_ written, the type found for it, mk reads the value at the call: write it`, also where the body would then be wrong
  - a junction would have a choice: `(def (f p:[num]->[num] g) g |> id |> p)` reports `with g:[num] written, the type found for it, id gets [num] by @junction apply and @junction map alike: write (id X), X the whole [num]`
- **A step that does not take the value it is handed**: the error is at that step, whatever follows it, and names the step and the value. The rule is one for every kind of function and every place: the top level, bodies, arguments, right sides, what is written where a function is taken:
  - `1 |> (assert 1)` reports `assert takes msg:text; here it gets a num: (assert c:num msg:text)`
  - `"a" |> (add 1)` reports `add takes n:num; here it gets a text: (add k:num n:num) num`; an operator `id + 1 takes num; here it gets a text`; a function variable `f takes num; here it gets a text`; with several parameters left `add takes (k:num, n:num); here it gets a text: ...`
  - a parameter whose type the signature leaves open is written with its type at the call: `if takes x:num; here it gets [text]: (if c:a->num p:a->b q:a->b x:a) b`
  - the first such step is reported: `"a" |> inc |> inc`; a step after it that reads nothing changes nothing: `"a" |> inc |> 2`
- **No junction for a value that fits**: where the value is of the type the step takes, or no `@junction` is in view at all, the error says that the value fits and that no `@junction` hands it on. After `(import @qualified std.flow)` and `(def (g n:num) n)`, with no junction definitions, `3 |> g` reports `g takes n:num; the value before it, a num, fits, but no @junction here hands it on: define or import one, as in (def @junction (apply step x) (step x)); @junction flow.apply would fit, but std.flow is imported only with @qualified: write (import std.flow)`, `3 |> id + 1` reports `id + 1 takes num; the value before it, a num, fits, but no @junction here hands it on: ...`, and `(list.filter (id == 2) xs)` reports `id == 2 takes num; the value before it, a num, fits, but no @junction here hands it on: ...`.
- **One that would fit does not count here** ([Names and modules](modules.md#import) section 3): where a module read in has a `@junction` or a `@convert` with which the place is right, but which does not count in this module, the error ends with its full name, why it does not count and what to write. It is named only where the check, made again with it, finds no error up to there.
  - not exported: `inc takes n:num; the value before it, a num, fits, but no @junction here hands it on: ...; @junction m.apply would fit, but m does not export it: write @export on it`
  - of a module that is not opened: `len takes l:[num]; 3 gives num; @convert m.one would fit, but m is imported only with @qualified: write (import m)`; also `m is imported only by other modules: write (import m)`
  - where one alone is not enough: `@junction m.apply and @convert m.one would fit together, but m does not export them: write @export on each`
- When the step is a call with no previous output, the reason is written: `(the program starts with no previous output)`, `(the body starts with no previous output)`.
  - The same is written when it is the program's value, or the result of the body of a recursive or redefined `def`: `the program writes its value, and inc is num->num (the program starts with no previous output): function values have no show`

**Lists and `X?` where `X` is needed**

- A list given where a number is needed: `(l |> inc) + 1` reports `(l |> inc) + 1 has operands of two types: [num] and num: write (inc X), X one num of [num]`
- An `X?` given where `X` is needed (an operand of an operator, a condition, another argument; [Evaluation](evaluation.md#convert) section 3.3): `inc takes n:num; o is num?, not a num: write (else D o)`, `o + 1 has operands of two types: num? and num: write (else D o)`
  - on the right side of a variable that has a type: `keep holds num, so it cannot be bound to num?: o is num?: write (else D o)`

**Function values and functions without a result**

- No previous output at the start of the program, and a function value written where another type is needed: `inc + 1` reports `+ needs a num; inc is num->num (the program starts with no previous output)`
  - in the statements of an imported module it writes `(module m starts with no previous output)` ([Evaluation](evaluation.md#top-level) section 6).
- A full call of a function without a result written where a value is needed, arguments of `print` included:
  - `print gives no value, where id takes x:a`
  - `(print (say 1))` reports `say gives no value, where print takes x:a...`
  - on the right side of a variable: `print gives no value, where y is bound`
- A function value of a function without a result given to a parameter: `print is a function without a result, which is no value, where id takes x:a`
- One bound to a variable, after `(def @inline (tell k) (print inc k))`: `t = (tell 1)` reports `t = (tell 1): (tell 1) gives a function without a result, which is no value (the program starts with no previous output), where t is bound`; a position of a tuple: `(1, (tell 1))` reports `(tell 1) gives a function without a result, which is no value (the program starts with no previous output), where a position of the tuple takes a value`; a value parameter: `(id (assert 1))` reports `(assert 1) gives a function without a result, which is no value (the program starts with no previous output), where id takes x:a`

- A step without a value, such as an assignment with no previous output, written where a value is taken: `(print (x = 3))` reports `x = 3 gives no value, where print takes x:a...`; in a tuple, `x = 3 gives no value, where a position of the tuple takes a value`
- A body without a value where the definition before gives one or the other way round: `def (g n): the body gives num, where its definition before gives no value`

**Operands**

- The two sides of `==` or `!=` have different types: `"x" == 3 compares text and num`
  - When one side is `X?` and the other `X`, the hint says to write out `X`: `o == 3 compares num? and num: write (else D o)`
- The two operands of another operator have different types: `1 + "x" has operands of two types: num and text`
- Where a number without a suffix is given and a suffix gives it the type needed, every one of these errors says it: `x holds u8, so it cannot be bound to num: 3 gives num; write 3u8`, `f takes v:u8; 3 gives num, not a u8; write 3u8`, `1i32 + 1 has operands of two types: i32 and num; write 1i32`
- A parameter takes no literal 0 (`@nonzero`, [The standard library (std)](std.md#declarations) section 1), as the divisor of `/` and `%` on integers: `x / 0: / takes no literal 0 as its divisor`, `(every 0 g): every takes no literal 0 as its n`

**Type parameters of foreign types** ([Values, types and pipelines](pipeline.md#foreign) section 4)

- The number of type parameters differs from the registered one:
  - `(def (f x:(array num num)) x)` reports `type (array num num) of parameter x: array has 1 type parameter, as in (array a); found (array num num)`
  - `num has no type parameters; found (num num)`

<a id="assignment"></a>
### 1.5 Assignment

What may be assigned, and what type the right side of an assignment must give ([Variables and scope](variables.md#assignment-rhs) section 6).

- Assigning to a function or a parameter.
- The right side of a global variable is not of its type:
  - `keep = (l |> inc)` reports `keep holds num, so it cannot be bound to [num]: (l |> inc) gives [num]`
  - `s = 8` reports `s holds text, so it cannot be bound to num: 8 gives num`
  - `keep = ns` reports `keep holds num, so it cannot be bound to [num]: ns is [num]`
- When a local variable is bound again:
  - the right side has a type different from before: `n holds num?, so it cannot be bound to [num]: (union id) gives [num]`. Where neither the first binding nor a use tells the type, two types bound later: `t is bound to num and to num?: write t:TYPE where it is bound first` ([Variables and scope](variables.md#locals) section 5).
  - another type is written for it: `h:num->num = inc |> h:text->num = 3` reports `h holds num->num, so it cannot be bound to text->num`, and `x:num = 3 |> x:text = "a"` `x holds num, so it cannot be bound to text`; so for a global variable (`keep:text = "a"`)
  - a value variable and a function variable are swapped: `f is a function variable, so it cannot hold the value 3 gives`
- The value is not of the type written for the name ([Variables and scope](variables.md#typed-names) section 8): `x:num = "a"` reports `x holds num, so it cannot be bound to text: "a" gives text`, `(a:num, b) = ("a", 1)` `position 0 of the tuple takes num; "a" gives text, not a num`, the branch `(some v:num)` on a `text?` `v holds num; the value it is bound to is text`; a name that is no type reports `x:foo = 3: unknown type foo; known: ...`
- What is bound to a function variable is no function of its type: after `(def (mk n:num) (add n))`, `h:num->num = (mk id)` reports `h holds num->num; on the num it is given, (mk id) gives num->num, not a num` (a call in it lacks a parameter, so it is the body of `h`), and `h:text->num = (mk 2)` reports `h holds text->num; (mk 2) gives num->num`
- The value of a function variable assigns to a local variable of the run it is in ([Function definitions](functions.md#function-values) section 8): `c = l |> g:[num]->[num] = (c = (union c id) |> id)` reports `the program binds g to a function value that assigns c, a variable of the run where g is bound: ...`
- A value variable holds a function value: `h = inc` reports `inc gives num->num, a function value: a variable holds one where a function type is written for it, as in h:num->num = ...`; `(h, k) = (f, 2)` reports `position 0 of (f, 2) gives num->num, a function value: a variable holds one where a function type is written for it, as in (h:num->num, k) = (f, 2)`. A type variable in the type is written `_`, so that what the error writes can be written: `as in q:num->_ = ...` ([Lexical structure and syntax](syntax.md#inferred-parts) section 4)
- An `=` written in a condition (`(if (id = 3) ...)`): `an assignment is a step; compare with ==`

<a id="definitions"></a>
### 1.6 Definitions: def, @junction, @convert, extern, foreign

Errors in the items that define functions, junctions, conversions, builtin functions and foreign types.

**`def`** ([Function definitions](functions.md))

- A `def` name the same as a variable or function.
- A redefined `def` with a different signature; definitions with and without `@inline` replacing each other ([Function definitions](functions.md#redefinition-recursion) section 6).
- Unknown attributes or types.
- A `def` with an operator name and no declaration of its module written before it, `(infix ...)`, or `(prefix ...)` with `@prefix`: `def (~~ a b): no (infix ...) of module program declares ~~ before it; a function with an operator name needs one` ([Function definitions](functions.md#def) section 1). The same for an `extern` and a trait method.
- A `def` with an operator name that does not have exactly two parameters (exactly one with `@prefix`) ([Function definitions](functions.md#def) section 1).
- `@prefix` written on a `def` whose name is not an operator name, or together with `@junction` or `@convert`.
- `@export` on a `def` that is no `@junction` and no `@convert`: `def @export: only a @junction or a @convert def is exported; an importer calls any other def by its name, so leave out @export`
- A `@convert` def with an operator name: `def @convert (^^ ...): a @convert def is no operator, so its name is letters, digits and _` ([Function definitions](functions.md#def) section 1).
- A parameter that is a word of the language, or repeated.
- A parameter used as two types, as a number and as a function for example.

**`@inline`** ([Function definitions](functions.md#inline) section 4)

- An `@inline` function is checked at its definition, as any `def`, and a call by its signature.
- Expanding a call gives no errors.

**`@junction` and `@convert`** ([Function definitions](functions.md#junction-defs) section 10)

- The wrong number of parameters; no body.
- Written together with `@inline`, or with each other.
- The next step is not inferred as a function.
- A `@convert` between two types of one outermost constructor, as `[num]` and `[text]` ([Evaluation](evaluation.md#convert) section 3.3).
- Called by name, calling itself included: `unknown name j`
- Defined again without the `@export` it had ([Function definitions](functions.md#junction-defs) section 10).
- After the program is read: two definitions that count in one module and whose types overlap, with neither more specific than the other and no third definition exactly at the overlap; or two with the same type.

**`extern`, `foreign` and `@default`**

- `extern` or `foreign` written outside the sources registered by the language and hosts.
- An `extern` whose name is no Rust name (an operator name) without `@rust PATH`: `extern @prefix !: ! is no Rust name: write @rust PATH`; reported by `install` ([Names and modules](modules.md#registered-only) section 7).
- A type's `@default` written on a type definition that does not have one parameter, or written twice ([Sum types, case and type definitions](sums.md#default) section 7).

<a id="traits"></a>
### 1.7 Traits and impls

Errors in traits, impls and constraints, and in std's `eq`, `ord`, `plus`, `arith`, `show` ([Traits and impls](traits.md#errors) section 6).

**Traits**

- A trait head that is not one parameter, a name without a module; a trait name written with a module.
- Type variables other than the trait's parameter, or unknown types, in a method signature; a parameter written `x:a...`; a method attribute other than `@pure`; repeated method names.
- A trait name the same as a type definition; a trait defined again otherwise in a later source text; an `impl` defined again there with another `@structural`, or whose methods need more than before.
- A method with the same name as a function, variable, `def` or tag of this module; a redefined method.
- An unknown trait.
- `where` written in a program.

**Impls**

- An `impl` type that is not a constructor with distinct parameters.
- An `impl` written in a module other than those of the trait and the type.
- Two impls for one type.
- Missing methods, extra methods, a method written twice.
- A method's `def` with attributes or the wrong number of parameters.
- A body that fixes the type's parameter to a concrete type.
- The impl of a `@pure` method that is not pure.

**At call sites**

- No impl at a call site (function types included).
- A needed impl on a type that cannot be settled (ambiguity, with no exceptions).
- A redefined `def` needing more constraints.

**std's `eq`, `ord`, `plus`, `arith`, `show`** ([Traits and impls](traits.md#builtin-traits) section 7)

| Where | The type needs |
|---|---|
| compared values: `==`, `!=`, `distinct`, `same`, `first` | `eq` |
| operands of `< > <= >=` | `ord` |
| operands of `+` | `plus` |
| operands of `- * / %` | `arith` |
| operands of `& \| ^ << >> ~` | `bitwise` |
| arguments of `print`, the program's value | `show` |

- Function values, and values containing them, have none of these ([Function definitions](functions.md#function-values) section 8); `(f inc)` through a type variable reports too.
- The type cannot be settled: `(print (empty |> distinct))`, `(print none)`.

Messages:

- `(a 1) == (a 1): t has no eq: write (impl (eq t) ...)`
- `(list.one (a 1)) |> distinct` reports `distinct: t has no eq: write (impl (eq t) ...)`
- `(a 1) < (a 1): t has no ord: write (impl (ord t) ...)`; `(a 1) > (a 1)` likewise reports `(a 1) > (a 1)`
- `print writes inc: num->num has no show: function values have no impls`
- `the program writes its value, and inc is num->num (the program starts with no previous output): function values have no show`

**`@derive`** ([Traits and impls](traits.md#derive) section 8)

- A `@derive` trait that is not `eq`, `ord` or `show`.
- Written twice.
- Carried types that have no impl.

<a id="sums"></a>
### 1.8 Sum types, type definitions and case

Errors in sum types, type definitions, tags and `case` ([Sum types, case and type definitions](sums.md)).

**Sum types**

- A sum with no tags; repeated tags; a sum `<...>` written anywhere but as the right side of a type definition.

**Type definitions**

- A type definition whose right side is not a sum `<...>` (another type, another type definition's name).
- Parameters that are not distinct names without a module.
- Unknown types on the right side; the wrong number of parameters.
- The same name as a foreign type; defined again in one module otherwise by a later source text; a name written with a module.
- Recursion not inside a sum; recursive parameters that are not its own parameters; a recursive type with no finite values.

**Tags**

- A tag with the same name as a function, variable, `def` or another tag of this module.
- A redefined tag.

**Fields** ([Sum types, case and type definitions](sums.md#fields) section 8)

- A definition that names only some of the positions a tag carries, or two of them alike; names in another tuple type.
- A value without one of the fields, with one twice or with one the tag does not have; fields no type has for a tag without names that carries no function.
- Fields and positions in one value or pattern; a field without its `.`.
- A pattern with a field the tag does not have, or with one twice.
- A field read or changed, `.FIELD` or `(.FIELD = VALUE)`, that no type seen has; that several have where nothing tells which, or where the uses of it fit none; that only some tags of its type have or have with other types; `.TYPE.FIELD` of a type not seen or without the field.
- A change of fields that no type has together, or of one field twice; a part of it without its field; one not in parentheses; a value of another type than the field's, or a step before it that gives another type.
- `a.FIELD` for a parameter or variable `a`, and `.FIELD` right after a value, `(f x).FIELD`.
- Symbols right before the `.` of a field, `|>.x` or `1,.x`, where they are no operator.

**`case`**

- Branches written wrong.
- A tag not of the type definition taken apart at its place (also one of the same name of another); a tuple pattern where there is no tuple, or one of another number of positions.
- Not complete and no `_`; a branch no value comes to; `_` not last; only `_`.
- A binding written for a tag without a value; a type written for `_`.
- Branches giving different types; some branches giving no value.
- The value taken apart does not fit.

<a id="definite-assignment"></a>
### 1.9 Definite assignment of local variables

A local variable must be bound by an assignment that **surely** runs before it is read (definite assignment; the rule depends only on structure, [Variables and scope](variables.md#locals) section 5).

- It applies to value variables and function variables, wherever they are written.
- Error: `reads variable t where it may be unbound: bind it (t = ...) before the read, not in an argument of a call`
- This is reported only for names bound by an assignment in this item.
- A name bound nowhere in this item and naming nothing at all reports `unknown name foo` wherever it is written ([Function definitions](functions.md#calls-closures) section 3).

<a id="reading"></a>
### 1.10 Reading

An item that does not read as the grammar writes it ([Lexical structure and syntax](syntax.md#grammar) section 3) is reported where reading stops. The lexical errors and those of numbers and literals are listed in [Lexical structure and syntax](syntax.md#lexical) sections 1 and 8.

- What follows an item or its end: `unexpected ( after the pipeline` (two items on one line), `expected ), found .`, `expected a name or (, found ]`
- Parentheses: `unclosed form: (print (1`, at the first parenthesis left open, its line written from there; `unexpected ): it closes no (`, at that `)`. They are found while a text is split into items, as an unclosed string is, so they are reported before any other error of the text, at their place in every command and for every file, also in a registered source by `install` and `check` (`toy/sym.tn:8:1: ...`)
- Steps and tuples: `expected = after x:num, found 3`, `expected , or ) in a tuple, found 3`, `expected an expression, found )`
- Bracket literals ([Lexical structure and syntax](syntax.md#literals) section 8): `expected , or ] in [...], found 2`, `an element of [...] is a value, not an assignment: x = ...`, `an element of [...] is one value or step: write a pipeline in parentheses, as in [(1 |> ...), 1]`, `no (literal "{_}" ...) is visible: {1, 2} has no type`; the items: `(literal "[_ ^ _]" ...): a bracket literal is written "[_]" or "{_}"` and the others listed there
- `def`: `expected (NAME) after def, found )`, `expected an attribute after @, found 3`, `unknown attribute @foo of def; known: @inline @prefix @junction @convert @export`, `expected a name after (def (, found 3`, `expected a parameter name or ) in (def (f ...), found 3`, `expected a type after :, found )`
- `trait`: `expected (trait [@ATTR] (NAME a) (METHOD PARAM:TYPE ...) RESULT ...), found (`, `expected a trait name after (trait (, found 3`, `expected a parameter or ) in (trait (t ...), found 3`, `expected ( of a signature after (trait, found m`, `expected a parameter NAME:TYPE or ) in (m ...), found 3`, `expected : after x, found )`, `m: @tail: the parameters of a method take no attributes`, `method @prefix (m ...): only an operator's name is written before its operand`
- `impl`: `expected (impl (TRAIT TYPE) (def ...) ...), found num`, `expected a trait name after (impl (, found 3`, `expected a type after the trait, found )`, `expected a type, found 3`, `expected (def (METHOD PARAM ...) BODY) in (impl (eq t)), found junk`
- `type`: `expected (type NAME <...>) or (type (NAME PARAM ...) <...>), found 3`, `unknown attribute @foo of a type; known: @derive @written @default @rust`, `(type (t) ...): a type without parameters is written (type t <...>)`, `expected a type parameter or ) in (type (t ...), found 3`, `expected ) after the type t names, found x`, `expected a trait after @derive, found 3`, `expected the function after @default, found 3`, `@written takes the pattern of a notation in quotes, as in @written "[_]"; found 3`
- Types: `expected | or > in <...>, found b`, `expected a tag in <...>, found 3`, `expected a type, found ,`, `expected a type argument, found ->` (`(array num->num)`)
- Declaration items: `expected (infix left|right|none N SYM ...) or (prefix N SYM ...), N a digit 0-9, found )`; `(literal ...)` items: `a.b: a suffix is a name without a module`, `(literal integer w zz.f): no module zz`, `(literal integer w io.zz): unknown function io.zz`, `(literal integer zz): unknown type zz; known: ...`
- Words of the language as names ([Lexical structure and syntax](syntax.md#call-or-group) section 6): `def (case x): case is a word of the language`, `def (f type): parameter type is a word of the language`, `literal = 3: literal is a word of the language, not a variable`, `trait is a word of the language and cannot be assigned`; the same for every word of the language, `import`, `foreign`, `rust` and `crate` among them (`import = 3: import is a word of the language, not a variable`); `_` is no name anywhere: `_ is a word of the language, which a pattern writes to bind nothing, and no value`, `expected a type name, found _, a word of the language, which is no name`

<a id="runtime"></a>
## 2. Runtime failures

Evaluation of a program that passed the check does not fail ([Evaluation](evaluation.md#model) section 0); only failures outside the language end a run.

- The error is at the call that failed, and only there (section 0): the `assert`, the call that went past the run's depth, the library function's call that gave the error; no calls that led to it are written. A failure inside a function that a library's source defines with `def` is at the program's call of that function, as that of an `extern` is; only an `assert`, or another function declared `@at`, written in that source is at its own place there.

- An `assert` that does not hold: the error is its `msg`.
- Recursion deeper than the run's set depth (default 2000), in a run in process: `recursion deeper than 2000 calls in f, the run's limit`
  - A program compiled to Rust does not count calls: it has no such error, and deep recursion goes on to new stack segments ([Function definitions](functions.md#redefinition-recursion) section 6).
  - Recursion is not checked before the run; the error comes when nested calls at runtime exceed the depth set for this run.
  - A `def` calling itself in tail position does not count as a level ([Function definitions](functions.md#redefinition-recursion) section 6).
- A library function's own failure, such as text that cannot be read.

A program compiled to Rust ([Using Rust libraries: tenonc](tenonc.md)) gives what the run in process gives where it succeeds, and fails where that fails; it keeps no text of the language's own for its failures:

- An `assert` that does not hold writes the same line, `msg` at the place of the `assert`: the place is written into the program when it is compiled. So does any function a library declares `@at` ([The standard library (std)](std.md#declarations) section 1).
- A library function's own failure writes the library's message alone, with no place and no function name: `invalid digit found in string`.
- Calls are not counted: recursion of any depth runs, on new stack segments where the stack runs low, and recursion without end runs until the system stops the process.

<a id="warnings"></a>
## 3. Warnings

Warnings do not stop the program: it runs as usual.

- How warnings are written out is up to the host that runs the program.

<a id="library-warnings"></a>
### 3.1 Definitions in the program's own module

Two warnings find definitions in the program's own module that nothing uses.

- A `def` never used: `(def (f p n) ...) is never used: it runs only where a later item calls it`
  - The head is written as in other messages (section 1), the last parameter included.
- A global variable that neither host code nor any pipeline or statement reads: `NAME is defined and never read`
  - `; did you mean keep?` is added when it is near a global variable that is read, by the distance of section 3.2.
  - It finds misspelled names (`kep = 3`).
- Definitions in imported modules (the program's libraries, and files imported elsewhere) get neither warning: they are for the programs that import them, and whether they are used does not depend on what the importing program writes ([Names and modules](modules.md#module-statements) section 3.1).

<a id="pipeline-warnings"></a>
### 3.2 Each pipeline and each def body

These warnings are checked separately for each `def` body, and for the program's own top-level statements together.

- The top-level statements share their local variables (the `t` bound by `1 |> t = 3 |> (print 1)`, the `a` and `b` of a top-level `(a, b) = ...`, a top-level function variable), so they are checked as one body: a variable read by any later statement is read. A `def` does not read them ([Variables and scope](variables.md#locals) section 5).
- The warnings of the top-level statements carry no prefix: `variable t is bound and never read`.
- In a session ([REPL](repl.md)), a later item may read a variable, so "bound and never read" is not given for top-level statements, nor any warning for a variable an earlier item bound.

**Misspelled global variable**

- A new local variable name differs from some global variable by one or two letters: `f: variable kep is a new local variable; did you mean keep?`; at the top level `variable kep is a new local variable; did you mean keep?` (`keep = 1` and `1 |> kep = 3 |> (print keep)`)
  - Names of 3 or 4 letters by 1, longer ones by 1 or 2 (edit distance).
  - It is given together with the "bound and never read" warning, to find misspelled global variable names.

**Unused parameter**

- A parameter not used in the body: `parameter q is never used in the body`
  - The same for every function, including a `def` without a body.

**Bound and never read**

- A local variable bound but never read: `variable t is bound and never read`
  - This includes an assignment that is the last step of its sequence, except the body of an `@inline` function, whose assignments to global variables last at the call ([Function definitions](functions.md#inline) section 4).
  - A call of an `@inline` function counts as its arguments and then the steps of its body, which join the sequence at the call: one whose body ends in an assignment, as the last step, is that assignment. This holds for the assignments written twice below too.
- A dead store: bound again at the same level with no read in between.
  - Arguments of calls count only by signature. The argument of a value parameter counts as running once, and bindings inside it are compared with those outside.
  - The argument of a function parameter may not run or may run several times, and bindings inside it are not compared with those outside. So storing a default and then overwriting it, as in `t = id |> (if c (t = id) id)`, does not count, nor does binding `t` in both branches of `if` and binding `t` again later.
- The same variable assigned twice in a row in the same sequence, with only assignments in between and no read of it.
  - Two assignments of one `@inline` call are reported in that function's body, not at the call.

**`_` covering no tag**

- A `_` in `case` that no value comes to: `the branch _ of case takes no value: ...`
  - Reported at the top level too.

**Dropped value**

- A step that does not read the previous step's output (`a |> t`, `a |> empty`, `a |> (inc n)`, `a |> (else 0 (index 0 t))`, `a |> (t |> ...)`) drops the value the previous step gave, which nobody read: `t does not read the previous step's output, which is dropped`
  - [Evaluation](evaluation.md#passing) section 2 lists the cases with no warning.
  - Bindings generated by `@inline` calls (`g#N`) give no warning either.
- In the step a warning writes out, a nested step that has this warning of its own is written `(...)`, so the total length of the warnings is linear, like the program. `1 |> (2 |> (3 |> 4))` reports:
  - `2 |> (...) does not read ...`
  - `3 |> (...) does not read ...`
  - `4 does not read ...`

**Top level and imported modules**

- Top-level statements of the program get every check of this section but the unused parameter (top-level statements form one sequence, like sequences elsewhere).
- The statements of an imported module are a sequence of their own and get only the dropped-value check.
  - In addition, a module's value does not leave this sequence, so a value given last and read by no later step also warns: `5 gives a value nobody reads`. Steps without a value are not reported.
  - These warnings are prefixed with `module M: ` (`module m: 2 does not read the previous step's output, which is dropped`), regardless of what the importing program writes ([Names and modules](modules.md#module-statements) section 3.1).
