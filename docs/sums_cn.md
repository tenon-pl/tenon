# 和类型、case 和类型定义

另见：`X?` 见《[值、类型和管线](pipeline_cn.md#opt)》 第 3 节；`@derive` 见《[trait 和实现](traits_cn.md#derive)》 第 8 节；接点见《[求值](evaluation_cn.md#junctions)》 第 3 节。

- **和类型**的值是几个选项之一：每个选项有一个**标签**，可以带一个值。
- `case` 按模式把值拆开：它的标签、标签带的值、元组的各个位置。
- **类型定义** `(type NAME <...>)` 定义一个和类型：它的标签、标签的构造子，以及写这个类型、打印它用的名字。每个类型定义是一个自己的类型；递归的类型由它写出。
- 本文件的例子都在《[求值](evaluation_cn.md#choosing)》 第 3.2 节的那组接点定义和两个函数之后运行：

```tenon setup
(def @junction (apply step x) (step x))                       # (apply step:a->b x:a) b
(def @junction (map step l) (list.map step l))                # (map step:a->b l:[a]) [b]
(def @junction (each step l) (list.flat_map step l))          # (each step:a->[b] l:[a]) [b]
(def @junction (keep_some step l) (list.filter_map step l))   # (keep_some step:a->b? l:[a]) [b]
(def @convert (some x) (opt.some x))                          # (some x:a) a?
(def @convert (one x) (list.one x))                           # (one x:a) [a]
(def (inc n:num) n + 1)
(def (add k:num n:num) n + k)
```

```tenon
(type (list a) <nil | cons: (a, (list a))>)
(type result <ok: num | err: text>)

(def (unwrap d x) x |> (case (some v) v none d))            # (unwrap d:a x:a?) a
(def (sum l) l |> (case nil 0 (cons (h, t)) h + (sum t)))   # (sum l:(list num)) num

(sum (cons (1, (cons (2, nil)))))                          # 3
(some 3) |> (unwrap 0)                                      # 3
3 |> some |> (case some inc none 0)                          # 4
```

**`X?` 是和类型**

- `X?` 是模块 `std.opt` 的类型定义 `(type @written "_?" @rust Option @default else (opt a) <none | some: a>)` 的写法（它的写法 `@written "_?"`，《[词法和语法](syntax_cn.md#types)》 第 4 节）。每个程序打开 `opt`，所以上面的 `some`、`none` 是它的标签。
- `(opt num)` 和 `num?` 是同一个类型：`case` 拆 `(list.index 0 l)` 给出的值，`(some 3)` 能给要 `num?` 的地方。
- 标签相同的别的类型定义（`(type (maybe a) <none | some: a>)`）是另一个类型：它的值不能给要 `X?` 的地方，反过来也不行；`X?` 的实现、接点和 `else` 它都没有。它的标签 `some`、`none` 是程序自己的，所以有了它之后不带模块的 `some`、`none` 是程序的：std 的写 `opt.some`、`opt.none`（第 3 节）。
- 本文的例子在 `tests/lang/eval-sum.tn`、`infer-sum.tn`、`parse-sum.tn`、`nested-patterns.tn`、`eval-opt.tn` 里运行。

<a id="sum-types"></a>
## 1. 和类型的定义和比较

和类型 `<TAG | TAG: TYPE | ...>` 只写在类型定义的右边；两个和类型来自同一个类型定义、参数也相同时，才是同一个类型。

- `(type color <red | green>)` 定义类型 `color` 和它的标签 `red`、`green`；别的地方都用名字写这个类型：参数和变量的类型、`extern` 的参数和结果、别的类型定义的标签。
- `TAG` 是一个名字（不带 `.`，不是 `_`）。`: TYPE` 是这个选项带的值的类型，可以是任何类型，函数类型和含函数类型的也行；不带值的选项只写标签。
- 带几个值时写元组：`cons: (a, (list a))`。它的位置可以有名字，叫**字段**：`acc: (name: text, balance: num)`（第 8 节）。
- 一个和至少一个标签，标签不重复。标签的顺序无关。
- 标签属于声明它的类型定义。两个类型定义是两个类型，标签写得一样也是，不论在一个模块还是两个模块：一个的值不能给要另一个的地方，`case` 拆一个时也不接受另一个的标签。
- `(list num)` 和 `(list text)` 是两个类型；类型定义的参数像外来类型的参数一样比较，没有标签带的参数也一样。

<details>
<summary>细节</summary>

**写法**

- `:` 后面的类型读到下一个 `|` 或 `>`。`->` 比 `|` 紧，所以 `<f: num->num | off>` 的 `f` 带一个函数。
- 标签用名字带别的类型定义的和：`(type yz <y | z>)`、`(type nest <x: yz | w>)`；也可以带它的 `X?`：`<a: yz?>`。
- 在别处写 `<...>` 是错误，在类型定义的和里面（`<x: <y | z>>`）、后面接写法（`(type t <a | b>?)`）也是。
- 类型的位置上一串符号按类型的需要切开（《[词法和语法](syntax_cn.md#lexical)》 第 1 节）：`<a: num?>` 读出 `num?` 的 `?`，然后是结束和的 `>`。

**打印**

- 和类型照它的类型定义写：`(list num)`、`(list text?)`、`result`。有写法的类型定义照写法写：`num?`、`(num->num)?`。
- 名字写最短的读得回的写法：它的模块看不见、或别的看得见的模块有同名的类型定义时带上模块（`signal.signal`）（《[名字和模块](modules_cn.md#printing-names)》 第 6 节）。所以两个模块里同名的两个类型打印得不一样：`(maybe num)` 和 `(opt2.maybe num)`。

**报错**

- `type <ok: num | err: text> of parameter x: a sum type is defined by (type NAME <ok: num | err: text>) and written by its name`（`(def (f x:<ok: num | err: text>) ...)`）；在类型定义里面是 `a sum type is defined by (type NAME <y | z>) and written by its name`
- `a sum has one or more tags: <>`
- `tag a appears twice in <a | a>`
- `f takes x:color; here it gets signal: (f x:color) num`；`get takes x:(maybe num); here it gets (opt2.maybe num): ...`

</details>

<a id="type-definitions"></a>
## 2. 类型定义：@derive、@written、@rust、递归类型

类型定义定义一个和类型；它的属性生成实现、给出它的写法、标出它是 Rust 的 `Option` 或 `Result`、或给出提示用的函数，它的右边可以引用它自己。

```text
(type NAME <...>)                 # 不带参数
(type (NAME a b ...) <...>)       # 带参数：各不相同、不带模块的名字，怎么拼都行
(type @derive eq @derive show (NAME a ...) <...>)   # 带生成的 eq、show 的实现
(type @written "_?" (NAME a) <...>)                # 它的写法，登记的源里（语言的 opt）
(type @rust Option (NAME a) <TAG | TAG: a>)        # 它的值是 Rust 的 Option，登记的源里
(type @rust Result (NAME a e) <TAG: a | TAG: e>)   # 它的值是 Rust 的 Result，登记的源里
(type @default F (NAME a) <...>)                   # 要带的值的地方给它时提示写 (F D X)，第 7 节
```

- 右边是就地写出的和 `<...>`：不能是别的类型，也不能是别的类型定义的名字（`(type res2 result)` 是错误）。参数是右边的类型变量，这是程序唯一能写类型变量的地方。
- 用类型定义照外部类型的写法：带参数的写在括号里，`(opt num)`（就是 `num?`）、`[(list text)]`、`(list (num, text))`；不带参数的只写名字 `result`。
- `@derive TRAIT` 给这个类型生成 `eq`、`ord` 或 `show` 的实现（《[trait 和实现](traits_cn.md#derive)》 第 8 节）；不写的话这个类型的值不能比较、不能写出。
- 类型定义属于所在的模块。名字是**类型名**，和函数、变量、模块名分开。
- 类型定义的右边、后面的项，都只能用前面的项里的类型定义。
- 类型定义的右边可以引用它自己，这时它是一个**递归类型**。引用写成它自己的参数原样（`(list a)`），要在和里面，至少一个标签不经过自己就有值。

<details>
<summary>细节</summary>

**类型定义的写法**

- 写法照外部类型的 `(foreign (table k v) obj)`。
- 右边的参数就是参数，它的名字在别处是看得见的类型时也一样；别的名字是它指的看得见的类型，不然是未知的类型（《[词法和语法](syntax_cn.md#types)》 第 4 节）。
- 类型定义是顶层的一项，任何源都可以写（也包括语言和宿主登记的源）。

**属性**

| 属性 | 意思 |
|---|---|
| `@derive TRAIT` | 给这个类型生成 `eq`、`ord` 或 `show` 的实现（《[trait 和实现](traits_cn.md#derive)》 第 8 节）；不写的话这个类型的值不能比较、不能写出 |
| `@written "PATTERN"` | 它的写法，如 `X?` 是 `opt` 的（《[词法和语法](syntax_cn.md#types)》 第 4 节）；只在登记的源里 |
| `@rust Option`、`@rust Result` | 标出编译后的代码和宿主函数把值当 Rust 的 `Option` 或 `Result` 持有的类型定义（见下）；只在登记的源里 |
| `@default F` | 给出报错提示用的函数（第 7 节） |

**`@written`**

- `@written "_?"` 让 `X?` 读成这个类型给参数 `X`，它的类型打印成 `X?`（签名、报错里照写 `num?`、`a?`）。模式的规则和报错见《[词法和语法](syntax_cn.md#types)》 第 4 节。
- std 的模块 `std.opt` 写 `(type @written "_?" @rust Option @default else (opt a) <none | some: a>)`；登记的源的写法在读任何签名之前读好。
- 它只管写法。`X?` 的值怎样交给下一步，由程序和库的 `@junction`、`@convert` 定义给出（《[求值](evaluation_cn.md#junctions)》 第 3 节）；核心不按名字认。

**`@rust Option` 和 `@rust Result`**

- 这样的类型的值，在编译成 Rust 的代码和有类型的宿主函数里（《[宿主怎样登记](host_cn.md)》 第 3 节）是 Rust 的 `Option` 或 `Result`。`@rust Option` 的类型，不带值的标签是 `None`，另一个是 `Some`；`@rust Result` 的类型，带第一个参数的标签是 `Ok`，带第二个的是 `Err`。它和写法无关：std 的 `opt` 还有 `@written`，`result` 没有。
- 读入的所有模块里，每一种至多一个类型定义带它。带 `@rust Option` 的有一个参数，名字是两个标签的和：一个带这个参数，一个不带值。带 `@rust Result` 的有两个参数，名字是两个标签的和：一个带第一个参数，一个带第二个。

**名字**

- `(type cons ...)` 和标签 `cons` 不冲突。
- 查找同函数名（《[名字和模块](modules_cn.md#lookup)》 第 4 节）：不带模块的 `list`，本模块有就是本模块的，否则是有它的打开的模块的；几个打开的模块都有时报歧义，写 `m.list`。
- 程序可以定义自己的 `opt`，也可以定义和 std 的外部类型同名的 `num`；之后不带模块写的这个名字是程序的，std 的写 `opt.opt`、`num.num`。写法 `X?` 仍是 std 的。
- 类型定义不能和本模块的外部类型同名（外部类型只由登记的源码声明），不重新定义：之后的源文本在它的模块里再定义它时要照原样写（《[名字和模块](modules_cn.md#define-in-module)》 第 5 节）。

**用在后面**

- 类型定义之间不能互相递归。
- 别的项（`def`、语句、变量的定义）用的类型定义和标签也要在它前面定义：它们的名字只在它下面看得见（《[程序](program_cn.md#program)》 第 1 节）。

**递归**

- 递归类型是同构递归。
- 引用要写成它自己的参数原样：`(list a)`，不能是 `(tree (a, a))`。
- 函数、`num`、`text`、外部类型、列表、`X?` 都算有值；元组要每个位置有值，和要有一个标签有值。所以函数可以取或给出这个类型自己：`(type s <a: num->s>)`、`(type t <k: t->num>)`。
- 递归类型和它展开一层的样子不是同一个类型，但程序写不出展开的样子，也看不出折叠和展开：构造子的参数是展开一层的类型、结果是递归类型，`case` 给分支的也是展开一层的类型。
- 另一个类型定义可以带着它：`(type (rose a) <rose: (a, (list (rose a)))>)`。

**打印**

- 打印程序时，程序的类型定义照写下的样子写在 `def` 之前。

**报错**

- `(type pair ...) defines a sum <...>; found (num, num)`（`(type pair (num, num))`）；`(type res2 ...) defines a sum <...>; found result`（`(type res2 result)`）；`(type t ...) defines a sum <...>; found <a | b>?`
- `unknown type b in (type (t a) <x: b>)`
- `maybe: @written is declared by a registered source`；`a type has @written once`
- `Rust paths are only declared by the sources the language and the host register`（程序里写 `@rust Option` 或 `@rust Result`）
- 登记的源里：`@rust Option is declared on opt and on maybe: one type has it`；`maybe: @rust Option is on a type of one parameter naming two tags, one carrying the parameter and one nothing, as in (maybe a) <none | some: a>`；`tried: @rust Result is on a type of two parameters naming two tags, one carrying the first and one the second, as in (tried a e) <ok: a | err: e>`；`maybe: @rust on a type names Option or Result, which holds the values of a sum of two tags; found Vec`
- `unknown attribute @derived of a type; known: @derive @written @default @rust`
- `opt has 1 type parameter, as in (opt a); found (opt num text)`（只写 `opt` 时 `found opt`）；`result has no type parameters; found (result num)`
- `maybe is ambiguous: opt2.maybe and optderived.maybe are both visible; write one of them`：两个打开的模块都有类型 `maybe`，程序自己没有定义
- 在声明了 `(foreign t obj)` 的登记源码 `w` 里：`type t is a foreign type of module w`（`(type t <z>)`）；`type maybe is defined again in module program, and differently: it has 0 parameters, not 1 parameter`
- `unknown type u in (type t <x: u>)`（`(type t <x: u>)` 在 `(type u ...)` 之前）
- `tree refers to itself as (tree (a, a)); a recursive type refers to itself with its parameters as written: (tree a)`
- `t refers to itself outside a sum: (type t t)`
- `s has no finite value: some tag must carry no s`（`(type s <a: s>)`）

</details>

<a id="tags"></a>
## 3. 标签和构造子

类型定义的每个标签是一个构造子：类型定义所在模块的一个函数，造出这个类型的值。

- 构造子的全名是 `模块.标签`：`(type (maybe a) <nothing | just: a>)` 写在模块 `m` 里就定义了 `m.nothing`、`m.just`。查找、全名、打开、歧义同别的函数（《[名字和模块](modules_cn.md#lookup)》 第 4 节）。
- 带值的标签取一个参数 `v`，不带值的标签没有参数，同 `empty`：

  ```text
  (some v:a) a?
  (none) a?
  (cons v:(a, (list a))) (list a)
  (ok v:num) result
  ```

- 所以构造全按调用的规则（《[求值](evaluation_cn.md#missing-args)》 第 1、4、8 节）：
  - `(some 3)` 写全；
  - `x |> some`、`x |> (some)` 由上一步的输出填入；
  - 单独的 `some` 没有上一步的输出时是函数值 `a->a?`，可以存进函数变量（`f:num->(opt num) = some`，类型写作 `num->num?`）、传给函数类型的参数；
  - `none` 是一个值，写在哪里都一样；
  - 标签有字段时可以按字段写，`(acc (.name = "ann", .balance = 0))`（第 8 节）；
  - 带元组的写 `(cons (1, nil))` 或 `(1, (cons (2, nil))) |> cons`。`(1, nil) |> cons` 是错误：`nil` 的类型变量在交过去的值里是定死的，而接点单向匹配（《[求值](evaluation_cn.md#choosing)》 第 3.2 节）。
- 标签可以带函数，单独带，或放在元组、`X?`、列表、别的和里面：

  - `(on v:num->num) sw` 的 `v` 是函数类型的参数，它的实参照任何这样的参数读（《[函数定义](functions_cn.md#function-params)》 第 2.2 节）：`(on inc)`、`(on (add 1))`、`(on (id + 1))`。`inc |> on` 把函数值 `inc` 交给它。
  - 值里存的是函数值，造出时复制它读的变量（《[函数定义](functions_cn.md#function-values)》 第 8 节）。
  - `case` 用写了类型的名字取出它：`(on f:num->num)`，或 `(on f:_->_)`（第 4 节）。

<details>
<summary>例子</summary>

各带自己的函数的规则，和读到才算出其余部分的流：

```tenon
(type rule <rule: (text, num->num)>)
rules = [(rule ("double", (id * 2))), (rule ("add one", (id + 1)))]
(def (apply_rule n:num r:rule) r |> (case (rule (name, f:num->num)) (name, (f n))))
rules |> (apply_rule 5)               # [(double, 10), (add one, 6)]

(type stream <done | more: (num, num->stream)>)
(def (evens n:num) (more (n, (id + 2 |> evens))))
(def (take k:num s:stream)
  (case
    (more (n, next:num->stream)) (if (k > 0) (list.concat [n] (take (k - 1) (next n))) empty 0)
    done empty
    s))
(take 4 (evens 0))                    # [0, 2, 4, 6]
```

任何类型的惰性列表。其余部分这个函数的类型 `num->(lz a)` 里有类型变量，程序写成 `_`（《[词法和语法](syntax_cn.md#inferred-parts)》 第 4 节）：

```tenon
(type (lz a) <nil | cons: (a, num->(lz a))>)
(def (from n:num) (cons (n, (id + n |> (id + 1) |> from))))
(def (take k:num l)
  (if (k == 0)
    empty
    (case nil empty (cons (x, next:num->_)) (list.concat [x] (take (k - 1) (next 0))) l)
    0))                                                                                              # (take k:num l:(lz a)) [a]
(def (each f l) (case nil nil (cons (x, next:_->_)) (cons ((f x), (next |> (each f)))) l))           # (each f:a->b l:(lz a)) (lz b)
(def (keep p l)
  (case
    nil nil
    (cons (x, next:_->_)) (if (p x) (cons (x, (next |> (keep p)))) (keep p (next 0)) 0)
    l))                                                                                              # (keep p:a->num l:(lz a)) (lz a)
(take 3 (from 0))                                     # [0, 1, 2]
(take 3 (each show (keep (id > 4) (from 0))))         # [5, 6, 7]
```

</details>

<details>
<summary>细节</summary>

**名字**

- std 的 `(type @written "_?" (opt a) <none | some: a>)` 定义了 `opt.none`、`opt.some`，每个程序都看得见。
- 两个打开的模块都有 `just` 时写 `opt2.just`。程序自己的类型定义有标签 `some` 时，不带模块写的 `some` 是程序的，std 的写 `opt.some`（《[名字和模块](modules_cn.md#lookup)》 第 4 节）。
- 一个模块里名字不重复：两个类型定义不能有同名的标签，标签不能和函数、变量、`def` 同名，也不能重新定义。
- 参数可以用标签的名字，并盖过它（第 4 节）。赋值或元组绑定绑定的局部变量不能用自己模块的标签的名字；打开的模块的标签的名字可以用，并盖过它。

**接点**

- 接点照常（《[求值](evaluation_cn.md#junctions)》 第 3 节）：`ok` 的参数是 `num`，所以 `[num] |> ok` 经 `map` 对每个元素调用，给出 `[result]`。
- `some` 的参数是类型变量，所以 `[num] |> some` 在 `apply`、`map`、`keep_some` 之间分不出；写 `(some l)`。
- 没有接点接得上时（`"a" |> ok`）是错误：`ok takes v:num; here it gets a text: ...`。
- 写出的参数类型不对时同一般的调用报错。

**函数值**

- 经类型变量带的函数值是同一个值：`(type (box a) <b: a | off>)` 之后，`(b inc)` 是 `(box (num->num))`。这时 `v` 是值参数，上一步的输出会填入单独写的函数名（`3 |> (b inc)` 带 4），同 `some` 一样。
- 函数类型的类型变量不管代表什么，参数的个数都不变（《[函数定义](functions_cn.md#function-values)》 第 8 节）：`(type (op a) <run: num->a | idle>)` 之后，`(op (num->num))` 的 `run` 带的是 `num->(num->num)`。`num->num->num` 也能给，成为取它第一个参数的函数：`(run add)`。

**报错**

- `just is ambiguous: opt2.just and optderived.just are both visible; write one of them`：两个打开的模块都有标签 `just`，程序自己没有定义
- `just is defined in module program as a tag of other and as a tag of maybe`；`... as a tag of maybe and as a def`
- `some gets [num] by @junction apply and @junction keep_some alike: write (some X), X the whole [num]`
- `ok takes v:num; here it gets a text: (ok v:num) result`
- `on takes v:num->num; "a" gives text, not a num`（有 `(type sw <on: num->num | off>)` 时的 `(on "a")`）
- `on takes v:num->num; here it gets a num: (on v:num->num) sw`（`3 |> on`）
- `m is @inline, a macro put in place where it is written, which is no function value: on takes v:num->num: (on v:num->num) sw; ...`（`(on m)`）

</details>

<a id="case"></a>
## 4. case

`case` 把和类型的值或元组拆开，运行第一个模式和它相符的分支。

```text
(case PAT BODY PAT BODY ... [_ BODY] [X])
```

- 被拆的值是最后一个参数。`case` 后面的项每两个一个分支：项数是奇数时最后一项是 `X`（写出的值），偶数时 `X` 由上一步的输出填入。
- **PAT** 是四种之一，其中的每个 `P` 又是一个模式，或者是一个名字：
  - `TAG`：这个标签的值，带什么都行；
  - `(TAG P)`：这个标签的值，它带的值符合模式 `P`；
  - `(TAG (P = .FIELD, ...))`：标签有字段时，写出的那几个字段的模式（第 8 节）；
  - `(P, P, ...)`：元组，各位置符合这些模式。
- 在 `P` 的位置，`NAME` 接受任何值，把它绑定到局部变量 `NAME`；`_` 接受任何值，不绑定：`(TAG _)` 和 `TAG` 一样，`(TAG (a, _))` 只绑定 `a`（《[词法和语法](syntax_cn.md#call-or-group)》 第 6 节）。名字是看得见的标签时就是那个标签：`(some none)` 是带着 `none` 的 `some`。别的名字可以和函数、全局变量、它所在的 `def` 同名，在分支里盖过它。
- 模式照写的次序试，取第一个相符的。
- 整个模式写 `_` 是**默认分支**，管剩下的所有值，只能写在最后。**写全**：每个值都有分支，或者有 `_`。
- **BODY** 是一项，同参数：名字、调用、表达式（`v + 1` 是一项）、字符串、元组、括号里的管线（`(some v) (v |> inc)`）。带值的标签的分支读这个值：没写最后一个参数的调用由它填入（`x |> (case some show none "none")`）。
- **只运行选中的分支**。分支模式里的名字属于那个分支；分支里的绑定绑定这次运行的局部变量，只在那个分支里算作已绑定。
- 各分支给出同一个类型 `R`，`case` 给出 `R`。

<details>
<summary>例子</summary>

```tenon
(type result <ok: num | err: text>)
(ok 3) |> (case (ok v) v (err e) 0)        # 3：项数是偶数，上一步的输出是 X
(case (ok v) v (err e) 0 (err "x"))        # 0：项数是奇数，最后一项是 X
(some 3) |> (case some inc none 0)         # 4：some 的分支读带的 3
(ok 3) |> (case ok inc _ 0)                # 4：_ 管 err
f:num?->num = (case (some v) v none 7)     # 没有 X，也没有上一步的输出：函数值
(f none)                                   # 7
l = [1, 2]
l |> (case (some v) v + 1 none 0)          # [2, 3]：经 map 对每个元素，经 @convert some 作成 some
```

```tenon
(type @derive show shape <circle: num | rect: (num, num)>)
(def (flat x) (case (some (some v)) v (some none) 1 none 2 x))             # (flat x:num??) num
(flat (some none))                                                         # 1
(def (both a b) (case ((some x), (some y)) x + y _ 0 (a, b)))              # (both a:num? b:num?) num
(both (some 1) (some 2))                                                   # 3
(def (wide s) (case (some (rect (w, h))) w * h (some (circle _)) 1 _ 0 s)) # (wide s:shape?) num
(wide (some (rect (2, 5))))                                                # 10
```

</details>

<details>
<summary>细节</summary>

**形式**

- `case` 是语言的形式（同 `def`、`import`；`case`、`type` 是保留字），不属于模块。

**被拆的值**

- 这只看项数，不看名字。
- `X` 和别的参数一样是一项（《[函数定义](functions_cn.md#value-params)》 第 2.1 节）。
- 没有写出 `X`、也没有上一步的输出时（程序开头、`def` 的函数体开头），`case` 是函数值 `S->R`（`S` 是它拆的类型，`R` 是它给出的），同少写最后一个参数的调用：`f:num?->num = (case (some v) v none 7)`。

**模式**

- 名字同别的局部变量分两种，由写没写函数类型定（《[变量与作用域](variables_cn.md#locals)》 第 5 节）：
  - 只写名字，或者写别的类型（`(some v:num)`、`(some (a:num, b))`），是值变量；类型和带的值核对（《[变量与作用域](variables_cn.md#typed-names)》 第 8 节）；
  - 名字后面写函数类型（`(some f:num->num)`、`(some (f:num->num, k))`）是函数变量：存带的函数值，在分支里照函数变量读（`(f 3)`、`3 |> f`）。
- 写的类型可以用 `_` 把一部分留给检查（《[词法和语法](syntax_cn.md#inferred-parts)》 第 4 节）；多态的 `def` 里，带的函数的类型含类型变量时必须这样写：`(type (op a) <run: num->a | idle>)` 之后，`(def (run_at n d o) (case (run f:num->_) (f n) idle d o))` 是 `(run_at n:num d:a o:(op a)) a`。
- 写在里层模式里的名字，或元组一个位置上的名字，类型就是它那个地方的类型，那里不做转换。
- 标签写错时，`(some nonee)` 是一个名字：绑定了没读的警告会指出它。
- 一个模式里写两次的名字绑定两次，后面的位置在后。
- 标签只在标签里查找，写法同函数名（可以写 `m.some`）；同名的函数（如 `@convert some`）不遮住标签，赋值绑定的局部变量也不遮住。
- 参数在函数体里盖过同名的标签，在模式里也一样：在 `(type t <a | b>)` 之后，`(def (f a) ...)` 的函数体里这个标签写 `program.a`，在模式里和别处都这样。
- 模式里的名字是标签，要有写在这一项之前的项给出它：类型定义，或打开它的模块的导入。写在这一项之后的标签不改变它：写在 `(type t <a | b>)` 之前的 `def` 里，`(some a)` 绑定 `a`，不论这个 `def` 还用到什么。
- 写了类型的名字，`(some a:t)` 或 `(some a:_)`，不会是标签：它绑定 `a`，在分支里盖过标签 `a`。打印程序时，那时已有同名的标签的名字就这样写。
- 总是相符的元组也可以用 `(a, b) = X` 拆开（《[元组](tuples_cn.md#binding)》 第 3 节）。

**拆哪个类型、写全**

- 各个模式定下 `case` 拆的类型：标签定下它的类型定义，元组的模式定下有这么多个位置的元组。所以 `(case (some (some v)) v _ 0 x)` 拆 `X??`，值交给它同交给一个取 `X??` 的函数。
- 在同一个地方（整个值、带的值或一个位置），第一个写了标签或元组的模式定下类型。那里别的模式要属于它：别的类型定义的标签是错误，同名的也是。
- 有值没有分支是错误，报错把它写成模式：`case on a?? has no branch for (some none)`。
- 没有值会到的分支是错误，因为它管的值前面的分支都管了：第二个 `(some v)`，或者 `(some v)` 后面的 `(some none)`。只有 `_` 时没有类型可定。
- `_` 一个值也不管时给警告（在 `def` 里前面写出函数名）。

**BODY**

- 含 `|>` 的管线要加括号。
- 带值的标签的分支在函数类型的位置上，同 `if` 的分支读 `x`；`(TAG NAME)` 另外把带的值绑定成 `NAME`。它读的总是最外层标签带的值：`(some (some v)) BODY` 里是里面那个 `X?`。
- 不带值的标签的分支同一个值参数的参数，开头没有上一步的输出：`none d` 的 `d` 是参数 `d` 的值，单独的 `inc` 是函数值。
- `_` 的分支和元组模式的分支读被拆的整个值。

**运行和名字**

- 别的分支不求值。
- 分支不是一次运行，也不是全局变量的作用域：同 `if` 的分支一样，写在里面的对全局变量的赋值在 `case` 之后仍然有效（《[变量与作用域](variables_cn.md#global-scope)》 第 1 节）；模式做的绑定不另成序列。它读写所在那次运行的局部变量。分支里的绑定，不管写在哪里（一步、最后一步、`(a, b) = ...`、调用的参数、函数变量），从那里到这次运行结束都绑定这个名字的局部变量：在它后面写的分支里、`case` 后面，每一层都是（《[变量与作用域](variables_cn.md#locals)》 第 5 节）。
- 它只在自己的分支里算作已绑定（同写在调用的参数里的绑定，《[检查与警告](errors_cn.md#definite-assignment)》），所以 `case` 后面读 `z` 是检查的错误 `reads variable z where it may be unbound: ...`，`(z 1)` 是值变量不接受参数的错误。`case` 之前绑定、在分支里赋值的变量，`case` 之后是那个值。
- 局部变量在一次运行里只有一种、一个类型，所以分支里有了 `(z = p)` 之后，在别的分支或 `case` 后面写 `z = "s"` 或 `z:num->num = inc` 是错误。
- 模式里的名字是分支自己的：别的分支和 `case` 后面看不到（`unknown name p`），模式里的名字在分支里遮住同名的局部变量，几个分支可以用同一个名字存不同类型的值（`(ok v) v (err v) (v == "e")`）。
- `@inline` 函数体里的 `case` 在每个调用处各展开一份，各自绑定。
- 绑定了却没读时照常警告。
- 打印程序、函数体和报错时，分支绑定的名字照写下的样子写，不写区分各分支、各次展开的改名（`(case (some v) (k v 1) none 0)`，`k takes t:text; v is num, not a text`）。

**`case` 给出的值**

- 各分支都不给出值时（`print`、`assert`、没有结果的函数），`case` 是没有值的步骤，原样传下收到的值。
- 一部分分支给出值、一部分不给出是错误。

**接点**

- 没写出 `X` 时，被拆的值经接点交给 `case`，同交给一个最后参数是被拆的类型的函数（《[求值](evaluation_cn.md#junctions)》 第 3 节）：
  - 一个值时拆它；
  - 列表时经 `map` 对每个元素拆；
  - 和类型的值经 `apply` 直接拆（`(list.index 0 l) |> (case (some v) v none 0)`）；
  - 拆 `X?` 的 `case` 收到 `X` 时经 `@convert some` 拆它的 `some`（`3 |> (case (some v) v none 0)` 给出 3）。
- 没有接点接得上时是 `case` 处的错误。
- 写出的 `X` 原样或经一个 `@convert` 交给它，接不上时报错（签名里分支写成以标签为名的参数）。
- 分支都不给出值时只拆一个值。
- `case` 是一个调用，写在哪里都一样：步骤、参数、表达式（`((some 3) |> (case (some v) v none 0)) + 1`）、函数类型的位置（`(filter (case (some v) (v > 2) none 0))` 对每个元素拆）。

**报错**

- `v holds num; the value it is bound to is text`（对 `text?` 写 `(some v:num)`）；`case takes x:(num, a)? here, for x:(a, b)?; o is (text, num)?`（对 `(text, num)?` 写 `(some (a:num, b))`）
- `f holds num->num, a function value: a branch of case binds one where a function type is written for it, as in (TAG f:num->num)`（带的值是函数而名字没写函数类型）；类型里的类型变量写成 `_`：`as in (TAG f:num->_)`
- `f holds num->num; the value it is bound to is num`（写的类型和带的值的类型不同）；`g holds num->num->num; the value it is bound to is num->(num->num)`（对 `(op (num->num))` 写 `(run g:num->num->num)`：要写 `g:num->(num->num)`）
- `expected a branch of case: TAG, (TAG PATTERN), (PATTERN, ...) or _; found (some v w)`；在里层是 `expected a pattern: NAME, _, TAG, (TAG PATTERN) or (PATTERN, ...); found 3`（`(some (some 3))`）
- `expected one pattern at each position of (PATTERN, ...), found some`（`(some x, some y)`：写 `((some x), (some y))`）
- `a is a parameter here, which hides the tag: write program.a`（`(type t <a | b>)` 之后的 `(def (f a) (case a 1 b 2 a))`）
- `inc is no tag: ...`；`unknown name somee; did you mean some?`
- `none carries no value: write none, not (none v)`；`(none _)` 也这样
- `_:num in (some _:num): _ binds nothing, so no type is written for it`
- `_ is a word of the language, which a pattern writes to bind nothing, and no value`（`(case (some _) _ none 0)`）
- `the branch _ of case comes last`
- `case takes a?; ok is a tag of result`；`case takes color; signal.halt is a tag of signal.signal`（别的类型定义的标签，同名的也是）；`case takes a?; (a, b) is the pattern of a tuple`；`case takes (a, b); (a, b, c) has 3 positions`
- `in (ok (some v)), (some v) stands for num; some is a tag of a?`（`ok` 带 `num`）；同样有 `(a, b) is the pattern of a tuple` 和 `(a, b) has 2 positions`
- `the branch (some w) of case never runs: the branches before it take all it matches`
- `case needs a branch for a tag or a tuple, which tells the type it takes apart`（只有 `_`）
- `case on a? has no branch for none: write none BODY, or _ BODY`；`case on a?? has no branch for (some none) and none: write (some none) BODY, or _ BODY`（写出前 8 个，其余写成 `and 2 more`）
- 警告：`the branch _ of case takes no value: ...`
- `unknown name v`（`(case (some v) v none 0) |> v`）
- 警告：`variable v is bound and never read`
- `the branches of case give num and text`
- `the branch none of case gives no value, where the others give one`
- `case takes x:result; here it gets a num: (case ok:num->a err:text->a x:result) a`

</details>

<a id="checking"></a>
## 5. 类型检查、相等和写出

和类型同别的类型一样，按它的类型定义和参数检查，照它们的 `eq`、`show` 的实现比较和写出。

- `def` 的签名照常推出、推广：`(def (head l) l |> (case nil none (cons (h, t)) (some h)))` 是 `(head l:(list a)) a?`。
- 写了类型定义名字的参数接受它的标签造出的值：`(def (f r:result) ...)` 可以给 `(ok 3)`。
- 和类型照它的 `eq`、`show` 的实现比较和写出，通常由 `@derive` 生成（`(type @derive eq @derive show (maybe a) <nothing | just: a>)`，《[trait 和实现](traits_cn.md#derive)》 第 8 节）。
- `==`、`!=`、`distinct`、`same`、`first` 要 `eq`；`print` 和程序的值要 `show`。

<details>
<summary>细节</summary>

**类型检查**

- 构造子的签名带类型变量，每个调用照常实例化。
- `case` 的分支各自读那个标签带的值的类型。
- 类型由类型定义带来，推断不需要开放的和。
- 推断的变量从不代表递归类型的一部分，所以 `(list twice)` 不能给要 `(list num)` 的地方（报两边的类型）。

**相等和写出**

- `@derive` 生成的实现要每个带的类型都有实现：带函数的和生成不了（`cannot derive show for sw: num->num has no show: function values have no impls`），带类型变量的和在参数有实现的地方有。程序可以自己写一个：`(impl (show sw) (def (show s:sw) (case on "on" off "off" s)))`。
- 两边的类型不同时照常报错。
- `X?` 的 `eq`、`show` 是语言写出的实现（`num`、`io` 两个模块里的 `(impl (eq a?) ...)`、`(impl (show a?) ...)`，《[trait 和实现](traits_cn.md#builtin-traits)》 第 7 节）。它们只对 `X?` 成立：标签相同的别的类型定义有它自己的实现，或者没有。

**报错**

- `(a 1) == (a 1): t has no eq: write (impl (eq t) ...)`
- `num->num has no eq: function values have no impls`（`(some inc) == (some inc)`）
- `compares num?? and num?`

</details>

<a id="values"></a>
## 6. 值

和类型的值是一个标签和它带的值。

- 同一个类型的值按标签比较：相同当且仅当标签相同、带的值相同。
- `@derive show` 生成的实现照构造的写法写：`nothing`、`(just 3)`、`(cons (1, (cons (2, nil))))`、`(rect (2, 5))`；标签有字段名时按字段写，`(acc (.name = ann, .balance = 0))`（第 8 节）。标签写名字，不写模块。
- `@derive eq` 生成的实现在标签相同、带的值相等时为 1。
- 宿主函数以 `Value` 取或给出和类型的值（《[宿主怎样登记](host_cn.md)》 第 7 节）。有类型的宿主函数和编译后的代码里，标了 `@rust Option`、`@rust Result` 的类型定义的值是 Rust 的 `Option`、`Result`（第 2 节），例如 `list.index` 给出的 `num?` 和 `sys.read` 给出的 `(result text text)`；别的和，编译后的代码用它自己写出的 `enum` 存，可以交给泛型的 Rust 函数（《[用 Rust 库：tenonc](tenonc_cn.md#params)》 第 3.1 节）。

<a id="default"></a>
## 7. `@default`

类型定义上的 `@default F` 给出一个函数：这个类型的值用在要它带的类型的地方时，报错提示用它。

```text
(type @written "_?" @rust Option @default else (opt a) <none | some: a>)     # 模块 std.opt
```

- `@default F` 写在 `(type` 之后，只用于提示；没写 `@default` 的类型定义不提示。
- 这个类型的值用在要它带的类型的地方时，报错写出 `write (F D X)`：`inc takes n:num; o is num?, not a num: write (else D o)`。
- `F` 要是两个参数的函数，先是默认值、后是这个类型的值，给出它带的值：`(F d:a x:(T a)) a` 是它的签名的特例（`T` 是这个类型定义）。

<details>
<summary>细节</summary>

**提示**

- 这些地方是：参数，写出的最后一个参数也是；运算符的操作数；有类型的变量的右边（《[求值](evaluation_cn.md#convert)》 第 3.3 节）。
- 提示用值的类型的类型定义的 `@default`：程序的 `(type (maybe a) <none | some: a>)` 没写 `@default` 就不提示，虽然 `X?` 有。
- 核心不认 `else` 这个名字。

**函数 `F`**

- `F` 要是读完整个程序后的一个函数。
- `@inline` 的 `def` 和别的一样有签名，照样检查。
- `@default` 只写在一个参数的类型定义上，写一次。

**`X` 是函数类型时**

- `else` 照常用（`(else inc o)`，`o:(num->num)?`，给出 `num->num`）。
- `else` 的 `d` 是类型变量的值参数，单独写在那里的函数名照《[求值](evaluation_cn.md#bare-names)》 第 4 节规则 2 读：没有上一步的输出时是它的函数值；有上一步的输出、又有接点接得上时由它填入（`1 |> (else inc o)` 里 `inc` 由 `1` 填入，于是 `a` 是 `num`，`o` 不合）。
- 要在那里给函数，先存进函数变量，或用 `case` 的函数变量拆它。

**核心不带 `X?` 的接点**

- 值有 `some` 时才调用下一步、把 `X` 作成 `X?` 这类做法，由程序或库写成 `@junction`、`@convert` 定义（《[函数定义](functions_cn.md#junction-defs)》 第 10 节）。

**报错**

- `maybe: @default nope names no function; @default names a function (nope D X) of a default and a value of maybe, giving what X holds, else D`
- `maybe: @default pick is (pick d:num x:num) num; ...`（形状不对）
- `two: @default else is on a type of one parameter, whose value the function gives with a default, as in (type @default else (two a) ...)`（`(type @default else (two a b) ...)`）
- `a type has @default once`
- `else takes x:num? here, for x:a?; o is (num->num)?`（`1 |> (else inc o)`）

</details>

<a id="fields"></a>
## 8. 字段

标签带的元组，它的位置可以有名字，就是标签的字段；这时造值、取值、换值、拆值都可以按字段写，也可以照旧按位置写。

```tenon
(type @derive show account <acc: (name: text, balance: num)>)

ann = (acc (.name = "ann", .balance = 0))                                  # (acc (.name = ann, .balance = 0))
(.balance ann)                                                             # 0
(def (rich a) (.balance a) > 100)                                          # (rich a:account) num
([ann] |> .name)                                                           # [ann]
(def (deposit n:num a) a |> (.balance = .balance + n))                     # (deposit n:num a:account) account
(ann |> (deposit 5))                                                       # (acc (.name = ann, .balance = 5))
(ann |> (.name = "bob", .balance = 7))                                     # (acc (.name = bob, .balance = 7))
(case (acc (who = .name)) who ann)                                         # "ann"
(acc ("bob", 7))                                                           # (acc (.name = bob, .balance = 7))：按位置写，同没有名字时
```

- **定义**：`TAG: (NAME: TYPE, ...)` 给每个位置写名字，要么全写，要么全不写；同一个标签里名字不重复。只带一个值也可以写名字，`circle: (r: num)`：标签带的就是这个 `num`，不是元组。
- 名字属于标签，不属于它带的值的类型：`acc` 是取 `(text, num)` 的函数；别处的元组类型都没有名字。
- **造**：`(TAG (.NAME = VALUE, ...))` 每个字段恰好写一次，次序随意。各个值照写的次序求值。每个值是一项，照 `(TAG (A, B))` 的那个位置读（第 3 节）。
- 这种写法只能作有这些字段的标签的实参，标签写 `TAG` 或 `MODULE.TAG`；在没有字段名的标签后面，同样的括号是普通实参，即换字段（见下）。`(acc ("ann", 0))` 和 `("ann", 0) |> acc` 同别的标签一样能用。
- **取**：`.FIELD` 是函数 `T->F`，`T` 是有这个字段的类型，`F` 是字段的类型：`.balance` 是 `account->num`。能写函数的地方都能写它，规则也一样：`(.balance a)`、`a |> .balance`、`(list.filter (.balance > 4))`。
- **属于哪个类型**：看得见的类型里只有一个有这个字段时，类型由字段定，同标签定 `case` 的类型。几个类型都有时，由关于这个值的一切说法定：给它写的类型、它前面的一步、它在前后的别的用法、对它取或换的别的字段。
  - 这样还剩几个时，由字段里的值的用法定：`v` 在一个类型里是 `num`、在另一个里是 `text` 时，`(.v a) + 1` 的 `a` 是前一个。
  - 最后必须只剩一个类型，否则是错误，要写出类型：写在值上，`a:person`；或写在字段前面，`.TYPE.FIELD` 或 `.MODULE.TYPE.FIELD`，如 `.person.name`。
- 类型有几个标签时，每个标签都有这个字段而且类型相同，才有 `.FIELD`；否则写 `case`。
- **换**：`(.FIELD = VALUE, ...)` 是一步 `T->T`：取一个值，给出除了这些字段都相同的值，类型和标签不变。原来的值不变。
  - 它是缺最后一个参数的调用，规则也一样：`a |> (.balance = 0)`；前面没有值时是函数值，`(list.map (.balance = 0) l)`；遇到列表时经 `map` 对每个元素换，`l |> (.balance = 0)`。
  - 每个 `VALUE` 是一项，照造值时那个字段的位置读。它要读前一步的值时，读到的是整个旧值：`(.balance = .balance + n)`。同一步里换的每个字段都读旧值，所以 `(.x = .y, .y = .x)` 是交换。
  - 换的是哪个类型，同 `.FIELD` 一样定，写出的字段合在一起算，各个值里读旧值的字段也算：`(.name = "x", .age = 1)` 是两个字段都有的那个类型。每个字段只写一次。
  - 直接写在标签后面时，是哪一种由标签的定义定：标签有字段名，`(acc (.name = "ann", .balance = 0))` 就是造值；没有，比如 `(type act <run: account->account>)`，括号就是普通实参，`(run (.balance = 0))` 带的是换字段的函数。
- **拆**：`case` 的分支里，`(TAG (NAME = .FIELD, ...))` 把左边的新名字绑定到右边的字段，次序随意；没写的字段不绑定。左边的写法同按位置的模式在那里的写法（第 4 节）：可以写类型，`b:num = .balance`；函数要写函数类型，`f:num->num = .run`；也可以是模式，`(some v) = .owner`、`none = .owner`。
- 一个值、一个模式要么按字段写，要么按位置写，不能混用。
- `.` 后面紧接着名字是一个字段（《[词法和语法](syntax_cn.md#lexical)》 第 1 节）。

<details>
<summary>例子</summary>

```tenon
(type rule <rule: (name: text, run: num->num)>)
(type @derive show shape <circle: (r: num) | rect: (w: num, h: num) | dot>)

double = (rule (.run = (id * 2), .name = "double"))
(def (go n:num r) (case (rule (f:num->num = .run)) (f n) r))               # (go n:num r:rule) num
(go 4 double)                                                              # 8
3 |> (circle (.r = inc))                                                   # (circle (.r = 4))
(def (area s) (case (circle (r = .r)) 3 * r * r (rect (h = .h, w = .w)) w * h dot 0 s))
(area (rect (.h = 2, .w = 5)))                                             # 10
```

```tenon
(type person <per: (name: text, age: num)>)
(type dog <dog: (name: text)>)
(type (box a) <box: (v: a, n: num)>)
(type event <start: (at: num) | stop: (why: text, at: num)>)

p = (per ("ann", 30))
(.age p)                                                                   # 30
(.name p)                                                                  # "ann"：p 是 person
(p |> (.name, .age))                                                       # (ann, 30)
(def (first_name a) (.person.name a))                                      # (first_name a:person) text：只写 .name 也可能是 dog 的
(def (about a) ((.name a), (.age a)))                                      # (about a:person) (text, num)：dog 没有 age
(def (held b) (.v b))                                                      # (held b:(box a)) a
(.at (stop ("done", 7)))                                                   # 7
age_of:person->num = .age
(list.map age_of [p])                                                      # [30]
```

```tenon
(type @derive show person <per: (name: text, age: num)>)
(type @derive show dog <dog: (name: text, owner: person)>)
(type (box a) <box: (v: a, n: num)>)
(type @derive show event <start: (at: num) | stop: (why: text, at: num)>)

rex = (dog ("rex", (per ("ann", 30))))
(rex |> (.name = "max"))                                                   # (dog (.name = max, .owner = (per (.name = ann, .age = 30))))
(rex |> (.owner = (.owner |> (.age = .age + 1))))                          # (dog (.name = rex, .owner = (per (.name = ann, .age = 31))))：字段里的字段
([(per ("ann", 30))] |> (.age = 0))                                        # [(per (.name = ann, .age = 0))]
(def (put x b) b |> (.v = x))                                              # (put x:a b:(box a)) (box a)
((stop ("done", 7)) |> (.at = .at + 1))                                    # (stop (.why = done, .at = 8))
older:person->person = (.age = .age + 1)
(older (per ("bob", 3)))                                                   # (per (.name = bob, .age = 4))

(type act <run: person->person | idle>)
(def (does a p) (case (run f:person->person) (f p) idle p a))              # (does a:act p:person) person
(does (run (.age = 0)) (per ("bob", 3)))                                   # (per (.name = bob, .age = 0))
```

</details>

<details>
<summary>细节</summary>

**名字**

- 字段是不带模块的名字，不能是 `_`。字段和别的名字都分开：它可以和函数、变量、参数、模块、类型、语言的词同名，几个标签也可以有同名的字段。
- 造值、拆值时，字段在和它写在一起的标签里查找，所以不用写模块。

**定义**

- 有字段的两个类型定义照旧是两个类型（第 1 节）；比较标签带的类型时不看名字。
- 打印类型定义时照写下的样子写出名字。

**造**

- 一个字段里绑定的名字，写在它后面的字段读得到。
- `@derive show` 生成的实现把值写成造它的样子，不管它是怎样造的：每个字段都写，照定义的次序，字段里的值照它的类型的 `show` 写。`print`、程序的值和 `repl` 也就这样写。只有一个字段时也一样，`(circle (.r = 2))`；同一个类型里没有字段名的标签照旧。
- 打印程序和报错时按字段写，次序照写下的。
- 有字段名的标签按位置带一个换字段的函数时，给它自己的括号：`(type act <run: (f: account->account)>)` 之后写 `(run ((.balance = 0)))` 或 `(run (.f = (.balance = 0)))`。

**取**

- `.FIELD` 在这些模块的类型里查找，某个标签有这个字段的都算：本模块、本模块导入的模块（带 `@qualified` 的也算）、每个程序都打开的模块；只由别的模块导入的不算。同标签一样，要写在类型定义的后面。
- 几个类型都有它时，只有一部分标签有它、或各标签里类型不同的那些类型不算在内。值已知是这种类型时是错误，提示用 `case`。
- `.TYPE.FIELD` 里的 `TYPE` 照类型名查找（《[名字和模块](modules_cn.md#lookup)》 第 4 节）：`@qualified` 导入的模块的类型要写模块，`.zoo.dog.name`。
- 类型带参数时，它是对每个实例都能用的函数，`(.v x:(box a)) a`。
- 字段是函数时，它给出这个函数，同任何给出函数值的调用：`(type rule <rule: (name: text, run: num->num)>)` 之后，`f:num->num = (.run r)`。
- 它不是模块的名字：不能定义、导入或替换，也不占变量和参数的名字：有字段 `name` 时照样能写 `(def (new name:text) ...)`。
- `a.balance` 是模块 `a` 的名字 `balance`（《[名字和模块](modules_cn.md#modules)》 第 2 节），从来不是 `a` 的字段。
- 打印程序时写 `.FIELD`；在打印处看得见的类型里，写在一起的字段自己说不出是哪个类型时，写 `.TYPE.FIELD`，不管类型是写出的还是检查找到的：有 `(type dog <dog: (name: text)>)` 时，`(def (f a:person) (.name a))` 打印成 `(def (f a:person) (.person.name a))`。所以会话的程序（类型都写在前面）在后来的类型也有这个字段之后，读回来还是一样（《[交互会话](repl_cn.md#commands)》 第 2 节）。报错时检查已经说出类型的也这样写，否则照原样写。

**字段属于哪个类型**

- 在运行前定下，然后这个字段就像在前面写了类型一样取或换。
- 说法写在哪里都一样，写在同一组互相调用的哪个 `def` 里也一样（《[求值](evaluation_cn.md#pending-types)》 第 3.5 节）。
- `(.name a)` 说的是 `a` 是其中一个类型的值，不是它们的列表：`a` 的另一个用法要 `[person]` 时是错误。`a |> .name` 才对列表的每个元素取。
- 别的类型的值，只有一个 `@convert` 能把它变成这些类型之一时，经它变过去。
- 字段里的值的用法最后才算。同别的没有东西说出类型的值一样，它照原样取它去的地方的类型：去加 `1` 就是 `num`，不算要经 `@convert` 变成 `num` 的。
- 去的地方要函数时，比如 `(list.map (.run r) l)`，如果这个字段在一些类型里是函数、在另一些里不是，就什么也说不出：不是函数的值在那里也行，作常函数。
- 换字段时，这些类型里都没有在这个字段放函数的，写出元组时也都没有放元组的，给它的值就马上读。否则怎么读要等类型定下，在这以前写在里面的什么也不说：有 `(type rule <rule: (name: text, run: num->num)>)` 和 `(type job <job: (name: text, run: num, pay: num)>)` 时，`(def (f a) a |> (.run = .run + .pay))` 要写出 `a:TYPE`。

**换**

- 各个值照写的次序求值，然后才造新值。一个值里绑定的名字，写在它后面的值读得到，这一步之后读不到。
- 类型不变：`(box num)` 不会变成 `(box text)`。要别的类型的值，就用标签重新造一个。
- 类型有几个标签时，标签和取到的值的一样；同 `.FIELD`，每个标签都要有这个字段而且类型相同。
- 字段里的字段一层一层换，没有 `.owner.age = ...`。
- 它写在括号里，要换的值不写在括号里：`x |> (.age = 0)`。
- 换一个没有别处再用的值的字段，时间和字段的个数无关；旧值还有别处要用时，复制它的字段组成的元组。算递归层数时它不是调用。

**拆**

- `_ = .FIELD` 不绑定，同位置上的 `_`，也不能写类型。
- 每个字段至多写一次。

**报错**

- `acc names some of its positions: name all of them or none`（`<acc: (name: text, num)>`）
- `acc has the field name twice`，定义、造值、模式里都是
- `acc needs the field balance`；`t3 needs the fields a and c`
- `acc has no field balanc; did you mean .balance?`；`acc has no field size; it has .name and .balance`
- `write a field with its dot: .name = ...`（`(acc (name = "a", balance = 1))`）；模式里是 `write a field with its dot: b = .balance`（`(acc (b = balance))`）
- `acc takes every position by its field or none: (acc (.FIELD = VALUE, ...))`；`a pattern takes every position by its field or none: (acc (NAME = .FIELD, ...))`
- `a pattern writes the new name first: (acc (NAME = .balance))`（`(acc (.balance = b))`）
- `two has no fields with names: write what it carries by position`（`(type pair <two: (num, num)>)`：`(case (two (x = .a)) ...)`，以及没有类型有字段 `a` 时的 `(two (.a = 1, .b = 2))`）
- `write .name = ... in parentheses: (.name = ...)`（`a |> .name = "x"`）
- `every part of a change writes its field: (.FIELD = VALUE, ...)`（`(.balance = 1, 2)`）
- `.balance is written twice in one change`；`.balance is a field of account and .age of person: one change is of one type`
- `.owner.balance: owner is a field, not a type: write (.owner = (.owner |> (.balance = ...)))`
- `(.balance = ...) takes x:account; here it gets a num`（`3 |> (.balance = 1)`）
- `no type here has a field balanc; did you mean .balance?`
- `.name is a field of person and dog, and nothing tells which it is here: write a:TYPE or .TYPE.name`（`(def (f a) (.name a))`）。类型多于四个时只列四个：`.name is a field of person, dog, cat, cow and 2 others`
- `.name is a field of person and dog, and none of them fits the uses of it here: write a:TYPE or .TYPE.name`（`(def (f a) (.name a) + 1)`）
- `.name is a field of person and dog; 3 gives num`（`(.name 3)`）；`.name is a field of person and dog; here it gets a num`（`3 |> .name`）；`.name is a field of person and dog; a is [person]: write a:TYPE`（`a` 的另一个用法要 `[person]`）
- `.name is a field of person and dog, and @convert lead_of and pet_of each turn team into one: write .TYPE.name`
- `.r is a field of shape and form, and none of them has it in every tag with one type: read it with case`
- `.r: shape has the field r only in its tag circle: read it with case`；`.r: the field r of shape is num in circle and text in ring: read it with case`；`(.r = ...)` 时是 `change it with case`
- `person has no field nam; did you mean .name?`（`.person.nam`）；`.persn.name: no type persn is seen here; did you mean person?`；`.dog.name: no type dog is seen here; dog is not opened: write .zoo.dog.name`
- `.balance takes x:account; 3 gives num`
- `a.balance is balance of a module a: a field is read as (.balance a)`：`a` 是参数或变量
- `(...).balance reads no field: write (.balance (...)) or (...) |> .balance`（`(f x).balance`）
- `what a field is given is one value or step: write a pipeline in parentheses, as in (.balance = (1 |> ...))`
- `the field balance takes num; "a" gives text, not a num`
- `the field run gives num->num, a function value: a branch of case binds one where a function type is written for it, as in (TAG (g:num->num = .run))`
- `expected ) after a tuple type, found :`：别的元组类型里写名字（`(def (f t:(a: num, b: num)) 1)`）

</details>
