# trait 和实现

另见：调用怎样拿到它的值，见《[求值](evaluation_cn.md#choosing)》 第 3.2 节；《[和类型、case 和类型定义](sums_cn.md)》；Rust 一侧见《[宿主怎样登记](host_cn.md#dictionaries)》 第 3 节。

- **trait** 声明一组函数（**方法**），对一个类型参数写出它们的签名。
- **实现**（`impl`）给一个类型写出这些方法。
- 调用方法时，用哪个实现由检查按参数的类型定下；运行时不按值查类型。
- 用到方法的 `def` 不必知道具体的类型：它的签名带一个**约束**（`where a: pretty`），由推断推出，程序不写。调用它的地方再按那里的类型定下实现。
- 本文件的例子都在《[求值](evaluation_cn.md#choosing)》 第 3.2 节的那组接点定义、一个函数，以及下面的 trait `pretty`、它的实现和 `show_it` 之后运行：

```tenon setup
(def @junction (apply step x) (step x))                       # (apply step:a->b x:a) b
(def @junction (map step l) (list.map step l))                # (map step:a->b l:[a]) [b]
(def @junction (each step l) (list.flat_map step l))          # (each step:a->[b] l:[a]) [b]
(def @junction (keep_some step l) (list.filter_map step l))   # (keep_some step:a->b? l:[a]) [b]
(def @convert (some x) (opt.some x))                          # (some x:a) a?
(def @convert (one x) (list.one x))                           # (one x:a) [a]
(def (inc n:num) n + 1)
```

```tenon setup
(trait (pretty a)
  (pretty x:a) text)

(impl (pretty num)
  (def (pretty x) "a number"))

(impl (pretty a?)                         # a? 即 (opt a)
  (def (pretty x) x |> (case (some v) (pretty v) none "none")))

(def (show_it x) (pretty x))              # (show_it x:a) text where a: pretty
```

```tenon
(def (twice x) (pretty x) |> (pretty))     # 错误：def (twice x): pretty: text has no pretty: ...
(show_it (some 3))                        # "a number"
(some 3) |> pretty                         # "a number"：同上
```

- std 的 trait `eq`（`==` 是它的方法）、`ord`（`<`、`<=`）、`plus`（`+`）、`arith`（`- * / %` 和前缀的 `-`）和 `show`（`print` 照它写出值）：第 7 节。`@derive`：第 8 节。
- 例子在 `tests/lang/traits-doc.tn`、`parse-trait.tn`、`infer-trait.tn`、`eval-eq.tn`、`eval-ord-arith.tn` 和 `eval-trait.tn` 里运行。

<a id="trait"></a>
## 1. trait 的写法

trait 是顶层的一项，任何源都可以写，写出一个类型参数和在它上面的一个或多个方法签名。

```text
(trait [@ROLE] [@rust PATH] (NAME a)
  METHOD
  ...)
METHOD := [@prefix] [@pure] [@rust RNAME] (MNAME PARAM:TYPE ...) RESULT
```

- `(NAME a)` 写 trait 的名字和它的**参数**：不带模块的名字，怎么拼都行（`a`、`elem`）。在这个 trait 里它就是参数，它的名字在别处是看得见的类型时也一样；它和程序别处写的名字无关。
- 至少一个方法。每个照 `extern` 的写法写出签名（《[标准库](std_cn.md#declarations)》 第 1 节）：每个参数写类型，结果写在后面。方法都给出一个值，所以要写结果。
- 方法名是名字（`pretty`、`size_of`）或运算符名，不能重复。运算符名的方法靠 trait 所在模块写在 trait 之前的声明成为运算符，和 `def` 一样（《[函数定义](functions_cn.md#def)》 第 1 节）：`(infix ...)`，两个参数；写 `@prefix` 的，`(prefix ...)`，一个参数。
- 方法的属性是 `@pure`（第 5 节）和写在唯一的操作数之前的运算符的 `@prefix`（第 7 节），写在签名前。
- `@ROLE` 和 `@rust` 只写在登记的源里（第 7 节和下面）。

<details>
<summary>细节</summary>

**头**

- 这一项之外没有类型变量（《[词法和语法](syntax_cn.md#types)》 第 4 节）。

**方法**

- 类型里可以写 trait 的参数和任何程序能写的类型，不管名字怎么拼（`(type t ...)` 之后的 `(m x:a y:t)`）；别的名字是未知的类型。`TYPE...` 不能写。
- 参数和结果可以是函数类型，规则同 `extern`。

**`@rust`**（只在登记的源里）

- `@rust PATH` 给出这个 trait 在 Rust 里的 trait 的路径。约束了 `extern` 的宿主函数经它收这个 trait 的实现的字典（《[宿主怎样登记](host_cn.md#dictionaries)》 第 3 节）。
- 方法名不是 Rust 的名字（运算符的符号）时，方法前写 `@rust RNAME` 给出它在 Rust trait 里的名字；别的方法就用自己的名字，Rust 关键字写成 `r#NAME`（`self`、`Self`、`super`、`crate` 要写 `@rust`）：`(trait @equality @rust tenon_std::num::Eq (eq a) @pure @rust eq (== x:a y:a) num)`。
- 约束了某个 `extern` 的 trait 要写 `@rust PATH`（`install` 查）。
- 写了 `@rust PATH` 时每个方法都要有 Rust 的名字；没写时方法不能写 `@rust`。
- 程序的 trait 不写它。`tenon repl` 的 `:browse` 列出的 trait 项不写 `@rust`（《[交互式会话](repl_cn.md#commands)》 第 2 节）。

**报错**

- `eg: a trait has one parameter, a name without a module, as in (eg a); found (eg a b)`
- `m: a method gives a value: write its type after (m ...)`
- `unknown type b in (trait (eg a) ...)`
- `a method takes the attributes @prefix and @pure; found @inline`
- `trait eg has no methods: write (trait (eg a) (METHOD PARAM:TYPE ...) RESULT)`
- `eg has two methods named m`
- `@prefix ~~: no (prefix ...) of module program declares ~~ before it; a function with an operator name needs one`（没有声明的 `@prefix (~~ x:a)`）；`@prefix ~~: a prefix operator takes one operand`
- `trait eq: == is no Rust name: write @rust NAME before the method`；`trait eq: == has a Rust name, and the trait no @rust PATH`；`trait eg: super is a Rust keyword with no raw form r#super: write @rust NAME before the method`
- `trait eg: @rust is written only in the sources the language and the host register`

</details>

<a id="trait-names"></a>
### 1.1 trait 名和方法名

trait 名是类型名，每个方法是 trait 所在模块的函数。

- trait 名是类型名，同类型定义（《[和类型、case 和类型定义](sums_cn.md#type-definitions)》 第 2 节）：属于定义它的模块，和函数、变量、模块名分开；在写 trait 的地方（`impl`、`where`）查找同类型定义。写类型的地方只查找类型：程序定义了 trait `num` 后，`x:num` 是 std 的 `num`。
- 方法是所在模块的函数：`(trait (pretty a) (pretty x:a) text)` 写在模块 `m` 里就定义了函数 `m.pretty`，签名是 `(pretty x:a) text where a: pretty`。
- trait 写在用到它的项（方法的调用、`impl`）之前：trait 和它的方法的名字只在它下面看得见，同类型定义。

<details>
<summary>细节</summary>

**trait 名**

- 不带模块的 `pretty` 和别的名字一样查找（《[名字和模块](modules_cn.md#lookup)》 第 4 节）：本模块有就是本模块的，否则是打开的模块的；几个打开的模块都有时报歧义，写 `m.pretty`。
- 一个模块里 trait 和类型定义不同名，之后的源文本在它的模块里再定义这个 trait 时要照原样写（《[名字和模块](modules_cn.md#define-in-module)》 第 5 节）。
- trait 不能和它自己模块的外部类型同名：一个模块里外部类型、类型定义和 trait 互不同名（《[值、类型和管线](pipeline_cn.md#foreign)》 第 4 节）。别的模块的 trait 可以用这个名字，比如程序的 `num`。

**方法名**

- 查找、全名、打开、歧义、打印同别的函数（《[名字和模块](modules_cn.md#lookup)》 第 4 节）。
- 一个模块里方法和函数、变量、`def`、标签互不同名；`def` 不能用方法的名字。
- 方法不能重新定义。
- trait 名和方法名可以相同，因为类型名和函数名分开。

**报错**

- `pretty is defined in module program as a type and as a trait`
- `trait pretty is defined again in module program, and differently: it adds the method pretty2`
- `trait t has the name of a type of module w`（登记的源 `w` 声明 `(foreign t obj)` 后又写 `(trait (t a) ...)`）
- `m is defined in module program as a method of other and as a method of eg`（`(trait (eg a) (m x:a) text)` 之后写 `(trait (other a) (m x:a) text)`）；`m is defined in module program as a tag of maybe and as a method of eg`（它之后写 `(type maybe <m | n>)`），类型写在前面时是 `m is defined in module program as a method of eg and as a tag`
- `def (m x): m is a method of eg; impls give it, not a definition`（`def` 用方法的名字）
- `pretty is a method of pretty; impls give it, not a definition`（重新定义方法）

</details>

<a id="impl"></a>
## 2. 实现（impl）

实现是顶层的一项，任何源都可以写，给一个类型写出一个 trait 的每个方法。

```text
(impl (TRAIT TYPE)
  (def (MNAME PARAM ...) BODY)
  ...)
```

- `(TRAIT TYPE)` 写 trait 和实现它的类型。`TYPE` 是一个类型构造子带各不相同的参数：`num`、`text`、外部类型 `(table k v)`（测试登记的），类型定义 `result`、`(list a)`、`(opt a)`（写作 `a?`，两种写法是同一个头），列表 `[a]`。不能是 `(opt num)`、`(table a a)`、单独的参数、函数类型或元组。里面是看得见的类型的名字就是那个类型：`(type t ...)` 之后 `(impl (eq t) ...)` 是 `t` 的实现，`(opt t)` 里的 `t` 不是参数；别的不带模块的名字是参数，怎么拼都行（`(impl (eq [elem]) ...)`）。
- trait 的每个方法恰好一个实现，写成 `def`：名字是方法名，参数个数同方法的签名，没有属性。只有前缀的方法写 `@prefix`（`(def @prefix (- x) ...)`）。
- `(TRAIT TYPE)` 之后只写方法：别的词或式子在它的位置报错。
- 参数的类型是方法的签名代入 `TYPE` 之后的类型：`(impl (pretty (opt a)) ...)` 里 `(pretty x)` 的 `x` 是 `(opt a)`。给参数写的类型就是这个类型，任何一部分可以写 `_`（`(def (pretty x:_?) ...)`，《[词法和语法](syntax_cn.md#inferred-parts)》 第 4 节）；名字怎么读由写法定，所以方法在那里取函数时，`f:_` 也是值。函数体要给出方法的结果类型。
- 实现可以要它的参数有别的 trait 的实现：`(impl (pretty (opt a)))` 的函数体调用 `(pretty v)`，`v` 的类型是 `a`，所以要 `a: pretty`。这个上下文由推断推出，不写。
- `impl` 只能写在 trait 所在的模块，或类型所在的模块；一个 trait 对一个类型只有一个实现。

<details>
<summary>细节</summary>

**头**

- 参数只在这一项里有意义。

**方法**

- 函数体照这个签名检查，同重新定义的 `def`（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）。
- 函数体不能把 `TYPE` 的参数定成具体的类型。
- 这些 `def` 不是模块的名字，只能经过方法调用。
- 函数体里的名字照所在的源查找。函数体可以调用别的 `def`、方法，也包括这个 trait 的方法，在别的类型或同一个类型上（递归的类型的实现这样调用自己）。

**`extern` 的方法**（只在登记的源里）

- 方法可以写成 `(extern @pure (MNAME PARAM:TYPE ...) RESULT [where ...])`，函数体在 Rust 里。
- 类型里的类型变量是 `TYPE` 的参数；签名要是方法的签名代入 `TYPE` 之后的样子；参数名可以不同。
- `where` 写它要的这些参数的实现（第 3 节）。
- Rust 的实现按全名 `MODULE.(TRAIT TYPE).MNAME` 找（测试登记的 `table.(weighted (table k v)).weight`）。

**结构化的实现**（`@structural`，只在登记的源里）

- 写在 `impl` 之后、头之前：`(impl @structural (eq num) (extern ...))`。
- 它声明这个实现等价于按值的结构比较、写出：数按值（浮点数按 IEEE 754 的 `==`：`NaN` 不等于任何值，`0.0` 等于 `-0.0`），文本原样，列表逐个元素，`X?` 和别的和类型按标签和带的值，宿主的外部值按宿主自己的比较和写出。
- 带参数时，那些参数的实现也是结构化的时候成立（`(impl @structural (eq [a]) ...)`）。
- 核心照这个标注走（第 7 节），不检查它是否属实，那是登记它的库的保证。
- 和类型的实现，只有它带的每个类型都有同一个 trait 的结构化的实现时才标，类型参数由实现的 `where` 要求。别的 `tenonc` 拒绝（《[用 Rust 库：tenonc](tenonc_cn.md#traits)》 第 5 节）。
- 只由源声明的库里，没有 `@clone` 的 `obj` 类型不标：它的 Rust 类型不一定实现 `Foreign`，标了也不说明什么。`tenonc` 拒绝这样的标注（《[用 Rust 库：tenonc](tenonc_cn.md#traits)》 第 5 节）。
- 只能标在 `@equality` 或 `@display` 的 trait 的实现上，方法要是 `extern`。程序写不出 `extern`，所以只有登记的源能标；没有标注的实现都不是结构化的。

**实现的上下文**

- 上下文由方法的函数体推出（`extern` 的方法由它的 `where` 给出）。
- 用这个实现时，参数代入的类型也要有那些实现。

**一致性**

- 类型所在的模块：

  | 类型 | 它的模块 |
  |---|---|
  | 类型定义 | 类型定义所在的模块 |
  | 宿主的外部类型 | 登记它的源的模块 |
  | `num`、`text` | 声明它们的 `num`、`io` |
  | `[X]`（外部类型 `array`） | `list` |
  | `X?`（`opt` 的类型定义） | `opt` |

- std 的 `(impl (eq [a]) ...)`、`(impl (show [a]) ...)`、`(impl (eq a?) ...)`、`(impl (show a?) ...)` 写在 trait 所在的 `num`、`io`。
- 一个类型一个实现这条对程序读入的**所有模块**的实现查。读入一个 `impl` 时，同一个 trait 已有的实现的类型和它的类型能是同一个类型就报错，除非那就是它的模块在之后的源文本里再定义的那个实现，它替换方法的函数体（《[名字和模块](modules_cn.md#define-in-module)》 第 5 节）。
- 每个类型定义是一个自己的类型：标签同 `X?` 的类型定义（`(type (back a) <some: a | none>)`）没有 `a?` 的实现，它自己的实现也不和它们冲突。
- 实现在读入它的程序里处处起作用，不管它的模块打开没有：实现不是名字，找到的只有一个。

**先后和打印**

- 同一个源里 `impl` 和 `def` 的先后不影响什么：约束在整个源读完后一起定下（第 4 节）。`impl` 和语句、全局变量的定义的先后也一样：`x = (list.max [(a 3)])` 可以写在 `(impl (ord t) ...)` 之前。`impl` 要写在它的 trait 之后。
- 打印程序时，程序的 trait 和 `impl` 照写下的样子写在类型定义之后、`def` 之前。

**报错**

- `the type of an impl is a type with distinct names as its parameters, as in (opt a); found (opt num)`
- `(impl (pretty (opt a))) has no pretty: write (def (pretty x) ...)`；缺前缀的方法时 `(impl (arith money)) has no -: write (def @prefix (- x) ...)`；写了 trait 没有的方法时 `+ is no method of arith; its methods: - * / % @prefix -`
- `k is no method of pretty; its methods: pretty`
- `(impl (pretty (opt a))) writes pretty twice`
- `expected (def (METHOD PARAM ...) BODY) in (impl (eq t)), found junk`（`(impl (eq t) junk (def (== x y) 1))`，位置在 `junk`）；`unexpected 5 after the pipeline`（`(impl ...) 5`）
- `def (m x y) in (impl (eg num)): m takes 1 argument: (m x:num) num`
- `def (m x) in (impl (eg num)): parameter x:text is num in (impl (eg num))`
- `def (m x) in (impl (eg num)): the def of a method has no attributes`
- `the body of pretty takes num?, where pretty in (impl (pretty (opt a))) takes a?`
- `extern declarations are only read from the sources the language and the host register`（登记的源以外写 `extern` 的方法）
- `(impl (ord num)): @structural marks an implementation of a trait @equality or @display, ...`；`@structural marks an implementation whose method is an extern`；`unknown attribute @fast; known: @structural`
- `(impl (sized text)) is written in module program; an impl is written in the module of sized (sized) or of text (io)`
- `tr t is implemented in imports.tr_of_program and in program: one impl for a type`：程序定义 `(type t <a>)` 后导入 `imports.tr_of_program`，它定义 trait `tr`，用全名写 `(impl (tr program.t) ...)`；程序接着又写 `(impl (tr t) ...)`

</details>

<a id="constraints"></a>
## 3. 约束（where）和签名

调用方法要它的类型有实现；在自己的类型变量上调用方法的 `def` 把这个要求作为签名里的约束交给调用它的地方。

- 调用一个方法要它的 trait 对那个类型的实现：`(pretty 3)` 要 `pretty num`。类型在检查时定下，所以实现也在检查时定下；没有实现是检查错误（第 6 节）。
- 一个 `def` 在自己签名的类型变量上调用方法（直接，或经过别的带约束的函数），推出的签名带上这个约束，写在结果后面：

  ```tenon
  (def (show_it x) (pretty x))                 # (show_it x:a) text where a: pretty
  (def (pair_it x y) ((pretty x), (pretty y))) # (pair_it x:a y:b) (text, text) where a: pretty, b: pretty
  ```

- 一个变量要几个 trait 时用 `+` 连起：`where a: pretty + sized`。
- 调用 `show_it` 的地方照那里的类型定下实现，所以约束是签名的一部分。
- 程序不写约束。

<details>
<summary>例子</summary>

用本文开头的 trait `pretty`、它的两个实现和 `show_it`：

```tenon
(show_it 3)                              # "a number"
(show_it (some (some 3)))                # "a number"：a? 的实现对它带的值调用 pretty，两层
(show_it (list.index 5 [3]))             # "none"
(show_it "a")                            # 错误：show_it: text has no pretty: write (impl (pretty text) ...)
```

</details>

<details>
<summary>细节</summary>

**方法的调用**

- 方法的参数是 trait 的参数时，它是类型变量（《[求值](evaluation_cn.md#choosing)》 第 3.2 节）：`[num] |> pretty` 同 `[num] |> id`。有 `apply` 和 `map` 时两个一样具体，要写出类型（`(pretty l)`）。
- 别的参数、调用的各种写法（写出最后一个参数、由上一步的输出填入、单独写的名字、部分应用、函数类型的位置）都同别的函数。

**约束**

- 变量按签名里第一次出现的先后，trait 按名字。
- 列出声明、打印程序时 `def` 的注释、报错里附的签名都写出约束。
- 约束在源读完后定下。某一项出了错时，它后面不用到它的那些项照样读完（它们的错误不报），约束照读到的定下，再写出这个错误。所以附的签名也带约束，后面的 `impl` 给的也在内。
- 函数值不能打印（《[函数定义](functions_cn.md#function-values)》 第 8 节），看签名用工具。测试里写 `# expect signature show_it: (show_it x:a) text where a: pretty`。
- `def` 的头不写含类型变量的类型，所以也不写约束；读回来再推一遍得同一个签名。
- 约束只在类型变量上。要的实现在具体的类型上时（`(pretty (some x))` 里 `a?` 的实现），换成那个实现的上下文代入后的约束（`a: pretty`）。
- 互相调用的 `def`（同一组）一起推出约束：组里的调用者带上被调者在共有的变量上的约束。
- `@inline` 的 `def` 和别的 `def` 一样带着函数体需要的约束：`(num.> x:a y:a) num where a: ord`。

**登记的源里的约束**

- `extern` 声明（`impl` 的方法和别的内置函数）可以在结果后写约束：`(extern @pure (weight t:(table k v)) num where k: weighted)`、`(extern @pure (distinct l:[a]) [a] where a: eq)`。
- 登记的源的 trait 在读它们的 `extern` 声明之前就读好，所以 `where` 可以写任何登记的源的 trait（本模块的、源导入的模块的，或写全名）。
- 宿主函数把这些实现的字典作为泛型的类型参数收下，每个约束一个 `&E`，按签名写约束的次序，`E` 是 trait 的 `@rust` 给出的 Rust trait（《[宿主怎样登记](host_cn.md#dictionaries)》 第 3 节）。它照 Rust 调用它们的方法（`eq.eq(cx, a, b)`）。

**重新定义**

- **重新定义**一个带约束的 `def`（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）时，新的函数体只能要原来签名里有的约束（可以更少）：之前读好的调用按原来的约束传实现。

**报错**

- `a program writes no constraints: the check gives them`
- `f is defined before as (f x:a) text where a: pretty; a later definition replaces it only with the same signature, not (f x:a) text where a: pretty + sized`

</details>

<a id="when"></a>
## 4. 什么时候定下、歧义

类型逐项推出，约束在整个源读完后才定下；要的实现落在什么都定不下的类型上是错误。

- 类型照常在每一项（或互相调用的一组 `def`）读的时候推出。
- 约束在**一个源读完之后**一起定下：这个源的每个 `def` 的约束、每个 `impl` 的上下文。所以同一个源里，一个 `impl` 的函数体可以调用后面才定义的 `def`，那个 `def` 又可以在别的类型上用这个 `impl`。
- **歧义**：要的实现落在一个什么都定不下的类型上，是检查错误，没有默认，没有例外。在 `def` 里是签名里没有的类型变量，在顶层是没有定下的类型。

  ```tenon
  (pretty none)                     # 错误：pretty needs pretty for a type nothing tells: write the type of a parameter or a variable, as in x:TYPE
  (def (f g) g |> (if ((pretty none) == "") id id))    # 错误：def (f g): pretty needs pretty for a type nothing tells: ...
  ```

<details>
<summary>细节</summary>

- 程序的顶层语句不推广：每一项的类型由它自己定下（《[求值](evaluation_cn.md#top-level)》 第 6 节），约束在检查整个程序时定下。
- `tenon repl` 的 `:t EXPR` 什么都不执行：它写出的类型的类型变量要的实现，作为这个类型的约束写出，`:t show` 写 `a->text where a: show`（《[交互会话](repl_cn.md#commands)》 第 2 节）。

**报错**

- `pretty needs pretty for a type nothing tells: write the type of a parameter or a variable, as in x:TYPE`

</details>

<a id="pure"></a>
## 5. `@pure` 的方法

带 `@pure` 的方法，每个实现都要是纯的，所以方法的调用按方法的声明判断纯不纯，不管用哪个实现。

- 纯的意思见《[求值](evaluation_cn.md#model)》 第 0 节。
- `def` 的函数体要纯：只读全局变量、元组、运算符、`@pure` 的函数和纯的 `def` 的调用。
- `extern` 要带 `@pure`。

<details>
<summary>细节</summary>

**报错**

- `(impl (pretty num)): pretty is @pure in pretty, and its body is not pure`

</details>

<a id="errors"></a>
## 6. 检查时的错误

trait 和实现的错误都在检查时报，求值不出错。

| 情形 | 报错 |
|---|---|
| trait 的头 | `eg: a trait has one parameter, a name without a module, as in (eg a); found (eg a b)` |
| 方法签名里的类型、没写结果 | `unknown type b in (trait (eg a) (m x:b) num)`、`m: a method gives a value: write its type after (m ...)` |
| 方法的属性、重复、没有方法 | `a method takes the attributes @prefix and @pure; found @inline`、`eg has two methods named m`、`trait eg has no methods: ...` |
| trait 名冲突、重复 | `maybe is defined in module program as a type and as a trait`、`trait eg is defined again in module program, and differently: it adds the method n`、`trait t has the name of a type of module w` |
| 方法名冲突、重新定义 | `m is defined in module program as a method of other and as a method of eg`、`def (m x): m is a method of eg; impls give it, not a definition` |
| 未知的 trait | `unknown trait egg; did you mean eg?` |
| `impl` 的类型 | `the type of an impl is a type with distinct names as its parameters, as in (opt a); found (opt num)` |
| `impl` 写的模块 | `(impl (sized text)) is written in module program; an impl is written in the module of sized (sized) or of text (io)` |
| 一个类型两个实现 | `tr t is implemented in imports.tr_of_program and in program: one impl for a type`、`show t is made by @derive and written again: one impl for a type`、`(impl (show t)) is defined again in module program, and differently: it is @structural` |
| 方法缺、多、重复 | `(impl (eg num)) has no n: write (def (n x) ...)`、`k is no method of eg; its methods: m`、`(impl (eg num)) writes m twice` |
| `impl` 里写了别的 | `expected (def (METHOD PARAM ...) BODY) in (impl (eq t)), found junk` |
| 方法的 `def` | `def (m x y) in (impl (eg num)): m takes 1 argument: (m x:num) num`、`... parameter x:text is num in (impl (eg num))`、`... the def of a method has no attributes`、`def (pretty x) in (impl (pretty (opt a))): the body of pretty takes num?, where pretty in (impl (pretty (opt a))) takes a?` |
| `@pure` 的方法不纯 | `(impl (sized num)): size_of is @pure in sized, and its body is not pure` |
| 没有实现 | `def (f x): pretty: text has no pretty: write (impl (pretty text) ...)`、`pretty: num? has no pretty: write (impl (pretty a?) ...)`、`pretty: [num] has no pretty: write (impl (pretty [a]) ...)` |
| 函数类型、元组 | `pretty: num->num has no pretty: function values have no impls`、`pretty: (num, num) has no pretty: a tuple has no impls`（`eq`、`ord`、`show` 的元组见第 7 节） |
| 写出的值、比较的值、运算符的操作数没有实现 | `print writes (a 1): t has no show: write (impl (show t) ...)`、`the program writes its value, and inc is num->num (the program starts with no previous output): function values have no show`、`(a 1) == (a 1): t has no eq: write (impl (eq t) ...)`、`distinct: t has no eq: write (impl (eq t) ...)` |
| `@derive` | `@derive takes eq, ord or show; found pretty: write (impl (pretty (maybe a)) ...)`、`(maybe a) derives eq twice`、`cannot derive eq for budget: plain has no eq: write (impl (eq plain) ...)`、`unknown attribute @derived of a type; known: @derive @written @default @rust` |
| 歧义 | `pretty needs pretty for a type nothing tells: write the type of a parameter or a variable, as in x:TYPE`（`(pretty none)`） |
| 重新定义多出约束 | `def (f x): f is defined before as (f x:a) text; a later definition replaces it only with the same signature, not (f x:a) text where a: pretty` |
| 程序写约束 | `a program writes no constraints: the check gives them` |

<a id="builtin-traits"></a>
## 7. std 的 trait：`eq`、`ord`、`plus`、`arith` 和 `show`

std 的源声明九个 trait，管相等、先后、相加、算术、整数的位、写出、数的转换读的东西、类型的零和数的大小与幂，每个程序都看得见（模块 `std.num`、`std.io` 都是打开的）。本节讲 `eq`、`ord`、`plus`、`arith`、`show`；`bitwise`、`number`、`zero`、`power` 见《[标准库](std_cn.md#num)》 第 5 节。

```text
(trait @equality (eq a) @pure (== x:a y:a) num)   # 模块 std.num：x 等于 y 时为 1
(trait @order (ord a)                       # 模块 std.num：x 在 y 之前、x 在 y 之前或等于 y 时为 1
  @pure (< x:a y:a) num @pure (<= x:a y:a) num)
(trait (plus a) @pure (+ x:a y:a) a)        # 模块 std.num：x 加 y；文本、列表接起来，x 在前
(trait (arith a)                            # 模块 std.num：x 减、乘、除 y，x / y 剩下的；0 减 x
  @pure (- x:a y:a) a @pure (* x:a y:a) a @pure (/ x:a y:a) a @pure (% x:a y:a) a @prefix @pure (- x:a) a)
(trait (bitwise a)                          # 模块 std.num：x 和 y 的位，x 移 n 位，x 的每一位取反
  @pure (& x:a y:a) a @pure (| x:a y:a) a @pure (^ x:a y:a) a @pure (<< x:a n:a) a @pure (>> x:a n:a) a @prefix @pure (~ x:a) a)
(trait @display (show a) @pure (show x:a) text)   # 模块 std.io：x 写成的文本
(trait (number a) @pure (bits x:a) num @pure (float_value x:a) f64 @pure (kind x:a) num)   # 模块 std.num：x 的位、最近的 f64、它的种类
(trait (zero a) @pure (zero) a)             # 模块 std.num：a 的零，sum 从它起
(trait (power a) @pure (abs x:a) a @pure (pow x:a n:a) a)   # 模块 std.num：x 去掉符号，x 的 n 次幂
```

- `==`、`<`、`<=`、`+ - * / %`、`& | ^ << >>` 和前缀的 `-`、`~` 是这些 trait 的方法，只写成中缀或前缀（`a == b`、`a <= b`、`-a`、带模块 `a num.< b`），不按名字写成调用。`!= > >=` 不是方法，是模块 `std.num` 的 `@inline` 定义（《[表达式](expressions_cn.md#operators)》 第 1 节）：一个类型有 `ord` 就有 `> >=`，有 `eq` 就有 `!=`。
- `eq` 的两边要是同一类型，没有例外：一边是 `X?`、另一边是 `X` 也是类型不同。
- 数和文本有 `eq`、`ord`、`plus`、`zero`、`show`，数类型还有 `arith`、`power`，整数类型有 `bitwise`；列表有 `plus`、`zero`；列表、`X?`、元组在它们带的值有时有 `eq`、`show`，元组还有 `ord`；类型定义经 `@derive` 或写出的 `impl` 有（第 8 节）；函数类型都没有（见下面的表）。
- 方法 `show` 是普通的函数：`(show x)`、`x |> show`。整个列表的文本写 `(show l)`；`[num] |> show` 报错。
- `print` 照每个实参的类型的 `show` 写出，用空格隔开；**程序的值**也一样写出，所以它们的类型要有 `show`：函数值不能写出。
- 类型定不下时同第 4 节的歧义，`print` 的参数、程序的值、比较也一样：`(print none)`、`empty == empty`。

<details>
<summary>例子</summary>

```tenon
l = [1, 2]
(def (txt n:num) (show n))
(show l)                   # "[1, 2]"：一段文本
l |> txt                   # [1, 2]：两段文本的列表
l |> show                  # 错误：show gets [num] by @junction apply and @junction map alike: write (show X), X the whole [num]
(print 1 "a" (1, "x"))     # 写出 1 a (1, x)
(1, 2) < (1, 3)            # 1：元组逐个位置比
```

</details>

<details>
<summary>细节</summary>

**Rust 的 trait**

源里还给每个写了 `@rust`（第 1 节）：

| trait | Rust trait | Rust 的方法名 |
|---|---|---|
| `eq` | `tenon_std::num::Eq` | `eq` |
| `ord` | `tenon_std::num::Ord` | `lt le` |
| `plus` | `tenon_std::num::Plus` | `add` |
| `arith` | `tenon_std::num::Arith` | `sub mul div rem neg` |
| `bitwise` | `tenon_std::num::Bitwise` | `and or xor shl shr not` |
| `zero` | `tenon_std::num::Zero` | `zero` |
| `power` | `tenon_std::num::Power` | `abs pow` |
| `show` | `tenon_std::io::Show` | `show` |

**角色的属性**

- `@equality`、`@order`、`@display` 告诉核心一个 trait 担任的角色。核心按属性找这些 trait，不按名字。

  | 属性 | 角色 | 方法要是 |
  |---|---|---|
  | `@equality` | 比较：`distinct`、`==` 的元组规则、结构化的比较 | 一个运算符，取两个参数类型的值，给出一个载体为 `word` 的类型（std 的是 `num`） |
  | `@order` | 先后 | 恰好两个这样的运算符：先是“在前”，再是“在前或相等” |
  | `@display` | 写出，给 `print` 和程序的值 | 一个方法，取一个参数类型的值，给出一个载体为 `str` 的类型（std 的是 `text`） |

- 元组的规则和 `@derive` 只对这三个；它们的结果是 trait 声明的那个类型。核心只看载体，不按名字认结果的类型。
- 属性写在 `trait` 之后、头之前。每个 trait 至多一个，每个属性至多一个 trait 有。
- 这些是读登记的源时的错误；程序的 trait 不能写角色的属性。

**运算符是方法**

- 程序的 trait 也能用运算符名作方法名，写在程序对它们的声明之后；写出来要有看得见的声明（《[词法和语法](syntax_cn.md#fixity)》 第 7 节）。写在操作数前的方法标 `@prefix`。
- 有运算符方法的 trait 的 `impl` 不要自己的声明：它的 `def` 按 trait 的方法定形状（程序里的 `(impl (eq t) (def (== x y) ...))`）。
- `ord` 没有超类：有 `ord` 不要求有 `eq`。

**`eq`**

- 这同其他 trait 的方法：`(some (some 1))` 和 `(some 1)` 也是类型不同。

**`show`**

- 它的参数是类型变量，所以列表交给它时 `apply` 和 `map` 一样具体（《[求值](evaluation_cn.md#choosing)》 第 3.2 节）。
- `(show l)` 给出 `[1, 2]`；每个元素的文本给元素类型的参数写函数（`(def (txt n:num) (show n))`，`l |> txt`）。
- `(list.index 0) |> show` 给出 `text`（none 写成 `none`）。

**实现**

| 类型 | `eq` | `ord` | `plus` | `arith` | `show` | 写在 |
|---|---|---|---|---|---|---|
| `num` | 同一个数 | 从小到大 | 加，回绕 | 《[表达式](expressions_cn.md#arithmetic)》 第 2 节的回绕算术 | 十进制 | `tenon-std/src/num.tn`、`tenon-std/src/io.tn` |
| `f64` | IEEE 754 的 `==`（`nan` 不等于任何值，`0.0` 等于 `-0.0`） | 从 `-inf` 到 `inf`，`nan` 和谁都比不出先后（`<`、`<=` 都是 0） | IEEE 754 | IEEE 754 | 能读回同一个值的最短的文本（《[标准库](std_cn.md#io)》 第 6 节） | 同上 |
| `u8 u16 u32 u64 i8 i16 i32` | 同一个数 | 从最小的值（有符号的从最负的）起 | 模 2^n 回绕 | 同 `num`，模 2^n 回绕 | 十进制，负数带 `-` | 同上 |
| `f32` | 同 `f64` | 同 `f64` | IEEE 754，单精度舍入 | IEEE 754，单精度舍入 | 能读回同一个 `f32` 的最短的文本 | 同上 |
| `text` | 同一段文本 | 逐个字节的字典序，前缀在前 | 接起来，`x` 在前 | 没有 | 原样 | 同上 |
| `[a]` | 长度相同、逐个位置按 `a` 的相等，要 `a: eq` | 没有 | 接起来，`x` 在前，同 `list.concat` | 没有 | `[x, y, ...]`，要 `a: show` | 同上 |
| `a?`（`opt` 的类型定义） | 都是 none 为相等，一个是 none 不等，否则按 `a` 的，要 `a: eq` | 没有 | 没有 | 没有 | 值照 `a` 的写，none 写 `none`，要 `a: show` | 同上 |
| `(dict k v)`（模块 `std.dict`） | 项数相同，每个位置的键和值照 `k`、`v` 的相等；需要 `k: eq`、`v: eq` | 没有 | 没有 | 没有 | `{a: 1, b: 2}`、`{}`；需要 `k: show`、`v: show` | `tenon-std/src/dict.tn` |
| 元组 | 语言的规则：每个位置的类型有 `eq` 时有，逐个位置比 | 语言的规则：每个位置的类型有 `ord` 时有，逐个位置看：`<` 成立的位置给出 1，`<=` 不成立的（在后，或比不出先后，如 `nan`）给出 0，否则看下一个；到头时 `<` 给出 0、`<=` 给出 1（`(nan, 1) < (nan, 2)` 是 0，同 Rust 的元组） | 没有 | 没有 | 同样，写成 `(a, b, ...)` | 无 |
| 宿主的外部类型 | 登记它的源写的实现（可以没有） | 同左 | 同左 | 同左 | 同左 | 登记它的源 |
| 类型定义 | `@derive eq` 或写出的 `impl` | `@derive ord` 或写出的 `impl` | 写出的 `impl` | 写出的 `impl` | `@derive show` 或写出的 `impl` | 类型定义所在的模块 |
| 函数类型 | 没有，也写不出 | 没有 | 没有 | 没有 | 没有 | — |

- 元组的位置个数不定，写不成有限个 `impl` 项，所以元组的实现是语言的一条规则。只对 `eq`、`ord`、`show`；程序的 trait 照旧没有元组的实现（`a tuple has no impls`）。`tenon-std/src/num.tn`、`tenon-std/src/io.tn` 各写注释说明它。
- 语言不给列表、`X?` `ord`。
- `plus` 有十个数类型、`text` 和列表的实现；`arith` 有十个数类型的实现。程序可以给自己的类型写（`(impl (plus money) (def (+ x y) ...))`、`(impl (arith money) (def (- x y) ...) ...)`），要写出全部方法：`plus` 一个，`arith` 五个。
- 只用 `+` 只要 `plus`：`(def (twice x) x + x)` 是 `(twice x:a) a where a: plus`，也收文本和列表。
- `ord` 的实现写出 `<` 和 `<=`。

**没有实现**

- 在没有实现的类型上比较、计算是检查错误：`(type t <a: num>)` 之后的 `(a 1) < (a 1)`，`>`、`<=`、`>=` 同样；`"a" - "b"`。
- 一个操作数是 `X?` 或列表、而另一个是 `X` 或要的实现在 `X` 上有时，提示写出 `X`：`(o < 3)`，或在列表上 map 出 `[num]` 的调用（`((l |> inc) < 3)`）。

**约束**

- 只用比较、算术的没写类型的参数，类型由检查给，签名带约束；字面量定下类型：

  ```tenon
  (def (lt m n) m < n)     # (lt m:a n:a) num where a: ord
  (def (add m n) m + n)    # (add m:a n:a) a where a: plus
  (def (sub m n) m - n)    # (sub m:a n:a) a where a: arith
  (def (inc n) n + 1)      # (inc n:num) num
  ```

**用到它们的内置函数**带约束：

```text
(extern @pure (distinct l:[a]) [a] where a: eq)
(extern (first p:[a]->[a]... l:[a]) [a] where a: eq)   # "和收到的值不同"逐个元素按 eq 比
(extern @pure (same r:a? x:a?) num where a: eq)
(extern (print x:a...) where a: show)
```

- 它们照约束收实现，所以写出的实现（不按结构比较的 `eq`）对 `==`、`distinct`、`same`、`first`、列表、`X?`、元组、derive 的和都给出同一个答案。

**`print` 和程序的值**

- `print` 的每个实参各有自己的类型：声明里只有最后一个 `TYPE...` 参数用到的类型变量（`print` 的 `a`）在每个实参处各是那个实参的类型（《[标准库](std_cn.md#declarations)》 第 1 节）。所以 `(print 1 "a" (1, "x"))` 对 `num`、`text`、`(num, text)` 各要一个 `show`。
- 没写实参时 `print` 取上一步的输出，要那个值的类型的 `show`。
- 程序的值在运行程序时写到 stdout，所以检查整个程序时要它的类型有 `show`。

**函数值不能写出**

- `print` 和程序的值照值的类型的 `show` 写出（`(extern (print x:a...) where a: show)`），函数类型没有 `show`（同 Haskell 的 `print` 要 `Show`，函数没有）。
- 函数变量、单独写的函数名、部分应用都是函数值（《[求值](evaluation_cn.md#bare-names)》 第 4、6 节）。含函数值的列表、元组、`X?`、和类型的值也一样没有 `show`。
- 经过类型变量传过去的也在检查时报出：`(def (f x) (print x))` 推出 `(f x:a) where a: show`，所以之后的 `(f inc)` 报错。

**歧义**

- 别的情形：`(print (empty |> distinct))`；`(print none)` 里 `none` 是 `a?` 的标签。
- 写出类型的写法：给参数写类型的 `def`（`(def (unset x:(opt num)) x)`，`(print (unset none))`），或让别的步骤定下它（`l |> (filter 0)` 在 `l` 是 `[num]` 时是 `[num]`）。

**结构化的实现**

- `eq`、`show` 的实现是**结构化的**，指它标了 `@structural`（第 2 节）、是 derive 的或是元组的规则，而且所带的实现也是结构化的。有标签带字段名的类型 derive 的 `show` 除外：值里没有字段名。
- derive 的和类型带着自己时（`(type @derive eq nums <nil | cons: (num, nums)>)`、`<leaf | node: [tree]>`），它自己算作结构化的，所以只看所带的别的实现。
- 实现是结构化的时，比较和写出只看值，不运行方法：`==`、`distinct`、`same`、`first` 按结构比较，`print` 和程序的值按结构写。别的实现都运行方法。
- 默认不是结构化的，由登记的源标出，核心不按名字认。std 标了十个数类型的 `eq`、`(eq text)`、`(eq [a])`、`(eq a?)`、`(eq (dict k v))`、`(show num)`、`(show text)`。`num` 以外的数类型的 `show`、`(show [a])`、`(show a?)`（值不写标签）、`(show (dict k v))` 没有标，运行它们的方法。
- 调用怎样运行实现的代码：《[宿主怎样登记](host_cn.md)》 第 3 节。

**报错**

- `trait eq has one role; found @equality and @order`
- `@equality is declared on eq and on eq2: one trait has it`
- `trait NAME: @order is on a trait whose methods are (== x:a y:a), or (< x:a y:a) and (<= x:a y:a), giving a type carried as word, or (show x:a) giving one carried as str`（三个角色同一段话）
- `unknown attribute @hash; known: @equality @order @display @rust`
- `trait same2: @equality is written only in the sources the language and the host register`（程序的 trait 写角色）
- `"x" == 3 compares text and num`；`o == 3 compares num? and num: write (else D o)`；`(some (some 1)) == (some 1)` 报两边的类型不同
- `show gets [num] by @junction apply and @junction map alike: write (show X), X the whole [num]`（`[num] |> show`）
- `(impl (ord money)) has no <=: write (def (<= x y) ...)`
- `(a 1) < (a 1): t has no ord: write (impl (ord t) ...)`（`>`、`<=`、`>=` 同样）；`"a" - "b": text has no arith: write (impl (arith text) ...)`
- `o < 3 has operands of two types: num? and num: write (else D o)`（`(o < 3)`）；`(l |> inc) < 3 has operands of two types: [num] and num: write (inc X), X one num of [num]`（`((l |> inc) < 3)`）
- `print writes inc: num->num has no show: function values have no impls`（`(print inc)`）；`print writes (inc, 1): num->num has no show: function values have no impls`（`(print (inc, 1))`）
- `the program writes its value, and inc is num->num (the program starts with no previous output): function values have no show`（最后一步给出 `inc` 的程序）
- `f: num->num has no show: function values have no impls`（上面的 `(f inc)`）
- `distinct needs eq for a type nothing tells: ...`（`(print (empty |> distinct))`）；`empty == empty needs eq for a type nothing tells: ...`；`print writes none needs show for a type nothing tells: ...`（`(print none)`）

</details>

<a id="derive"></a>
## 8. `@derive`

类型定义上的 `@derive TRAIT` 给它生成那个 trait 的一个普通的实现。

```tenon
(type @derive eq @derive show (maybe a) <nothing | just: a>)
(type @derive eq @derive show (list a) <nil | cons: (a, (list a))>)
```

- 写在类型定义的项上，`(type` 之后、头之前；每个 `@derive` 后面一个 trait 名，一个 trait 写一次。
- 能 derive 的只有带角色（`@equality`、`@order`、`@display`）的 trait：std 里是 `eq`、`ord` 和 `show`。
- 它生成一个普通的 `impl`，写在类型定义所在的模块：

  | trait | derive 的实现 |
  |---|---|
  | `eq` | 两个值的标签相同、带的值按它的类型的 `eq` 相等时为 1（带的值是元组时照元组的规则） |
  | `ord` | 先按标签的名字排（和类型的标签没有先后，所以只能按名字）；标签相同时按带的值的 `<`、`<=`；不带值的标签相同时 `<` 是 0、`<=` 是 1 |
  | `show` | 不带值的标签写名字；带值的写 `(TAG VALUE)`，带的值照它的类型的 `show` 写；标签有字段名时写 `(TAG (.FIELD = VALUE, ...))`，字段照定义的次序，各照它的类型的 `show` 写（《[和类型、case 和类型定义](sums_cn.md#fields)》 第 8 节）；标签只写名字，不写模块 |

  ```tenon
  (type @derive ord (shape a) <dot | box: a | circle: (a, a)>)
  (box 9) < (circle (1, 1))           # 1
  (circle (1, 2)) < (circle (1, 3))   # 1
  ```

- 上下文由带的值的类型推出，同写出的 `impl`（第 2 节）：`(maybe a)` 的 `eq` 要 `a: eq`。
- 不写 `@derive` 的类型定义没有 `eq`、`ord`、`show`：比较、打印它的值都报错。

<details>
<summary>细节</summary>

**写法**

- 报错列出看得见的能 derive 的 trait。
- 类型定义的别的属性报错（`@written`、`@rust Option` 见《[和类型、case 和类型定义](sums_cn.md#type-definitions)》 第 2 节）。

**生成什么**

- 方法的结果是 trait 声明的类型。
- 带的值的类型的实现都是结构化的时，derive 的 `eq`、`show` 也是（第 7 节）；有标签带字段名的类型的 `show` 不是。
- `show` 写出 `(just 3)`、`(cons (1, nil))`、`(acc (.name = ann, .balance = 0))`。
- 递归的类型定义（`list`）带的值里的它自己用这个实现。
- `@derive` 生成的实现不再写一遍：`(type @derive show t <a>)` 之后写 `(impl (show t) ...)` 报错。

**上下文**

- 带的类型没有实现时报错。

**标签相同的类型定义**

- 标签相同的类型定义，不论在一个模块还是两个，各是自己的类型（《[和类型、case 和类型定义](sums_cn.md#sum-types)》 第 1 节），各有自己的实现：标签同 `X?` 的类型定义给自己 derive `eq`、`ord`、`show`，`X?` 一个也得不到。

**打印**

- 打印程序时照写下的样子写类型定义的项（带 `@derive`）；生成的实现不另写，列出声明时也不写。

**报错**

- `@derive takes eq, ord or show; found pretty: write (impl (pretty (maybe a)) ...)`
- `(maybe a) derives eq twice`
- `unknown attribute @derived of a type; known: @derive @written @default @rust`
- `cannot derive eq for budget: plain has no eq: write (impl (eq plain) ...)`（`(type plain <p>)` 之后的 `(type @derive eq budget <b: plain>)`）
- `show t is made by @derive and written again: one impl for a type`
- `(a 1) == (a 1): t has no eq: write (impl (eq t) ...)`；`print writes (a 1): t has no show: write (impl (show t) ...)`

</details>
