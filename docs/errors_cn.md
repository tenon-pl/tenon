# 检查与警告

全部错误和警告的目录；每一条都链到管它的规则所在的文档。

另见：《[求值](evaluation_cn.md)》；《[变量与作用域](variables_cn.md)》；《[函数定义](functions_cn.md)》；《[trait 和实现](traits_cn.md)》；《[和类型、case 和类型定义](sums_cn.md)》。

**例子的前提**：本文件的例子都在《[求值](evaluation_cn.md#choosing)》 第 3.2 节的那组接点定义和下面几行之后运行：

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
o = (list.index 5 l)                            # num?，none
(type t <a: num>)                               # 没有 eq、ord、show 的类型定义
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
## 0. 错误在哪里

在源里有位置的错误写成一行 `PATH:LINE:COL: MESSAGE`（`prog.tn:3:6: unknown name sqrr; did you mean sqr?`）；没有位置的错误，如读不了的文件、安装库的错误、用错的命令行，只写 `MESSAGE`。前面不加 `error:` 这样的词。

- 读错误、检查错误和运行时失败（第 2 节）都有位置：在程序自己的文本里、在它导入的文件里，或在它导入的库登记的源里；编译成 Rust 的程序只给声明为 `@at` 的函数（如 `assert`）的失败位置（第 2 节）。`install` 和 `check` 在登记的源里发现的错误也有，在写错的那一项，不在用到它的项：`(type ...)` 项里不认得的类型就在那里的那个名字上（`lib/w.tn:2:18: unknown type nope in (type t <b | c: [nope]>); ...`），有没有 `extern` 用这个类型、在哪里用都一样。
- `LINE` 和 `COL` 从 1 数起。`COL` 数字符，不数字节：`数` 占一列。
- 位置是消息所说的东西开始的地方：读拒绝的那个记号；检查拒绝的名字、参数、属性、实参、模式、类型、变量的读取、表达式或步骤（`prog.tn:1:9: def (f _): parameter _ is a word of the language`，在那个 `_`）；只有消息说的是整个项时才是项本身，如一个名字定义了两次、几个项互相使用；失败的那个调用。消息先写出部分所在的项或步骤时（`def (f _): ...`、`x = (1 + _): ...`），位置仍是那个部分。
- 绑定里，说变量装不下某个值的错误在那个值上，如果右边写出了它（`(h, k) = (f, 2)` 在 `f`，`x = 1 |> x = "a"` 在 `"a"`），否则在模式里的那个变量上（`(h, k) = t` 在 `h`）；说模式里的模式和它的值对不上的错误（`((a, b), c) = (1, 2)`）在那个里面的模式上；说给已装着别的类型的变量写的类型的错误在那个变量上。顶层变量装不下它的值（`f = sq`，一个函数值）时，错误在那个值上。括号里的赋值的位置是它的名字或模式开始的地方，不是那个 `(`。
- 调用需要的 impl 在它得到的值的类型上没有时，错误在函数名上（`(num "3")` 在 `num`），标签少给了字段时在标签上；运算符表达式不论有没有括号，都从它的第一个操作数开始。
- `PATH` 是文件给出或找到时的路径：程序的文件按命令行上写的，导入的文件按程序的目录和模块的路径（`lib/util.tn`），库登记的源是它的模块名给出的路径，`std.list` 是 `std/list.tn`，`toy` 是 `toy.tn`，库从文件读入的也是这样：不写机器上的路径。分隔符在每个平台上都是 `/`，Windows 也是（`C:/work/prog.tn`）。导入成环的信息也这样写各个文件。不是文件的文本按它从哪里来命名：`tenon -e SOURCE` 是 `<-e>`，`tenon -` 是 `<stdin>`，`tenon repl` 读的每一项是 `<repl>`，行从这一项的第一行数起（一个 `:{` ... `:}` 块是一项），宿主不给名字的文本是 `<source>`（《[宿主怎样登记](host_cn.md#running)》 第 6 节）。
- 消息里提到第二个位置时写全：`k is already defined at prog.tn:1:1: a source text defines a name once`、`f is defined at prog.tn:2:1 as (f x:num) num; a later definition replaces it only with the same signature, not ...`。
- 消息里引用的源照原样：`prog.tn:4:5: k = "five": k holds num, so it cannot be bound to text: "five" gives text`。

<a id="check-errors"></a>
## 1. 检查错误

读完程序后检查，出错时拒绝整个程序。

- 只报第一个错误；一个源里按读的次序，一个名字定义了两次的错误在先（第 1.1 节）。
- 第一个错误后面的项仍读完，好定下签名的约束，但它们的错误不报（《[trait 和实现](traits_cn.md#constraints)》 第 3 节）。
- 报错和警告写 `def` 的头时写出各参数的名字，`def (f p q)`；参数多于 12 个时写前 4 个和总数：`def (f p0 p1 p2 p3 ... (4000 parameters))`。打印出的程序和签名仍写整个头。

<a id="top-level"></a>
### 1.1 顶层和定义次序

**顶层**

- 读了顶层不一定绑定过的局部变量：`the program reads variable t where it may be unbound: ...`
- `import` 写在顶层以外；没有这个模块的登记的源或文件；成环。
- 一个源文本里定义了两次（《[程序](program_cn.md#define-once)》 第 1.1 节）；错误报在第二个定义上，写出第一个的位置（第 0 节）：
  - 函数、变量、类型或 trait：`k is already defined at prog.tn:1:1: a source text defines a name once`
  - 运算符的声明：`~~ is already declared infix at prog.tn:1:1: a source text declares an operator once`
  - 一种字面量：`integer literals are already bound at prog.tn:1:1: a source text binds a kind of literal once`
  - `impl`：`(impl (show t)) is already defined at prog.tn:2:1: a source text implements a trait for a type once`
- 之后的源文本再定义同一个变量时存的是另一种值（《[变量与作用域](variables_cn.md#top-level-definitions)》 第 7 节）：
  - 全局变量和顶层的函数变量互换：`NAME is defined at PATH:LINE:COL as A; a later definition replaces it only with the same kind of value, not B`
  - 全局变量换了类型：`s = 3: s holds text, so it cannot be bound to num: 3 gives num`
- 全局变量的定义定不下类型：`e = empty: empty gives [a]: a variable holds a value of one type, which its definition decides: write e:TYPE = ...`
- 一行写了几项：`;` 报 `unexpected character ';' in pipeline`（《[词法和语法](syntax_cn.md#lines)》 第 2 节）。

**定义次序**（《[变量与作用域](variables_cn.md#top-level-definitions)》 第 7 节）

下面几条直接读或在它调用的函数体里读，都在检查时报错：

- 一步读它自己定义的名字：`n = n * 2 reads n, the name it defines`（`m.n = n * 2`，模块 `m` 里有 `n = 2`）
- 一步读一个定义在它之后执行的变量：替换的定义在被替换的位置执行，所以模块 `m` 里有 `p = 1`，接着是 `q = 2` 时，`m.p = q * 2` 报 `p = q * 2 reads q before it is defined`
- 文本里有合适的 `@junction` 或 `@convert`，但这一项在它之前读（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）：
  - 在 `import` 上面，而它写在这个 import 下面或用到它下面的东西：`m = (tl 3) takes @convert one, which is defined below the import at prog.tn:4:1: write that import before this item`（还有 `which uses what is defined below the import at ...` 和 `which uses n before it is defined: define n before this item`）。是导入的模块的时：`m = (tl 3) takes a @junction or a @convert of the import at prog.tn:3:1: write that import before this item`。上面也有一个对变量的定义合适、但给出的类型不同时：`m = (3 |> inc) is read before @junction wrap, which is defined below the import at ...`
  - 在它上面的另一个的函数体用到这一项：`def (h x) takes @convert one, which is read after @convert some, which uses this item: define it above @convert some`
- `@junction` 或 `@convert` 的函数体用到的一项，用的和文本别处会用的不是同一个：`def (h) takes @convert one where @convert two fits too, which uses this item: write the call of a function there instead`；原因是上面几种时，`uses this item` 换成那里的说法
- 没有定义过的变量是未知的名字：`(print keep2)` 报 `unknown name keep2; did you mean keep?`
- 两项经由全局变量互相用到，如 `(def (f n:num) n + x)` 之后的 `x = (f 1)`：`this item uses the item at prog.tn:1:1, which uses it: only functions (def without @inline) may use each other`（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）

<a id="names"></a>
### 1.2 名字和模块

未知或有歧义的名字、和符号连写的名字、没有合适声明的运算符。

**未知的名字**

- 未知的变量、函数，写在任何位置（步骤、调用的参数、赋值的右边、`print` 的参数）都按一般的未知名字报：`unknown name bogus`
- 这个位置看得到的某个名字像是它的笔误时加上 `; did you mean any?`；哪些名字、多近：《[函数定义](functions_cn.md#calls-closures)》 第 3 节。
- 名字里没有符号字符：
  - `keep-whole` 是表达式 `keep - whole`，报 `unknown name whole`
  - `keep/half` 报 `unknown name half`
- 定义或声明所定义的名字和符号连写，不是一个名字：`(def (add+ x:num) x)` 报 `a name is letters, digits and _, an operator name only symbols: add+`

**运算符**（《[词法和语法](syntax_cn.md#precedence)》 第 5、7 节）

- 中缀写的运算符名没有看得见的中缀声明（前缀的同理）：`+. is no infix operator here: no visible (infix ...) declares it`
- 空白只在一边：`write a - b: an infix operator has space on both sides or neither`
- 操作数开头的运算符后面有空白，照看得见的声明报：`write -1: a prefix operator stands right before its operand`（有前缀声明）；`write a == b: an infix operator stands between its operands`（只有中缀声明，如 `(== 1 2)`）；`~~ is no operator here: no visible (infix ...) or (prefix ...) declares it`（都没有）
- `a -b` 而 `-` 也有看得见的中缀声明：`a -b: write a - b or a (-b)`，不论两项在哪里（`(3 -1)` 也是）
- `none` 级别的运算符连写：`1 < 2 < 3: < does not chain; write parentheses`
- 同一个符号同一种看得见两个声明：`+ is declared infix twice here: num (infix left 5) and program (infix left 5)`
  - 在第二个变得看得见的声明项或 `import` 上报。
- 声明项写错：`expected (infix left|right|none N SYM ...) or (prefix N SYM ...), N a digit 0-9, found up`
- 一项里同一个符号写两次；符号带模块。

**模块**（《[名字和模块](modules_cn.md#import)》 第 3、4、5 节）

- 名字有歧义：本模块没有它，几个打开的模块有它，而且它们不全是由类型选的函数（《[求值](evaluation_cn.md#by-types)》 第 3.7 节）。
- 几个同名函数类型选不出：一个都不合适（`fits none of its functions here`），几个都合适（`the types do not tell which`），或有一个的某个参数没写类型，或有的不给值、有的给值。
- 带模块的名字：读入的模块没有一个这样叫，或都没有这个名字，或不止一个有而类型选不出（《[名字和模块](modules_cn.md#lookup)》 第 4 节）。
- 给别的模块新建名字。
- 局部名字带 `.`。
- import 没给模块名，或给的模块名有不是名字的段；一个登记的源和一个文件、一个文件和程序用同一个模块名；登记的源的文件用了别的名字。

<a id="wording"></a>
### 1.3 报错怎样说值

报错按类型的名字说值；没有给某个类型另起的名词。

| 值 | 写成 |
|---|---|
| 不带参数的外部类型的值 | `a NAME`，名字以 a、e、i、o 开头时写 `an NAME`：`a num`、`a text`、`an i32`（`inc takes n:num; here it gets a text`） |
| 函数 | `a function` |
| 别的 | 它的类型：`[num]`、`num?`、`(list num)` |

没有结果的函数（`print`、`assert`、函数体不给值的 `def`）的类型不是程序写得出的类型：报错和警告写类型的地方都把这种类型写成 `a function without a result`，在别的类型里面也一样。`f:num->num = print` 报 `print is a function without a result, which is no value, where f is bound`。

**类型错误怎样写**

- 先写要它的地方，再写那里写的东西：`地方; E gives G`；`E` 是单独一个名字时是 `E is G`。
  - 实参：`inc takes n:num; ...`；声明的类型里有类型变量时 `s2 takes y:num? here, for y:a; ...`
  - 元组的位置：`position 0 of the tuple takes num; ...`；写出的列表的元素：`element 0 of [...] takes num?; ...`；字段：`the field balance takes num; ...`；函数变量：`h holds num->num; ...`；操作数：`+ needs a num; ...`
- 变量：`x holds T, so it cannot be bound to G: E gives G`。
- 要同一个类型的两个操作数：`E has operands of two types: A and B`，`==` 和 `!=` 是 `E compares A and B`。
- 一步不收前面的值：`inc takes n:num; here it gets a text: ` 和签名。
- 一个值两处要不同的类型：`x goes where A and where B: write x:TYPE`。

**提示**

- 值是 `X?` 或别的带一个类型参数 `X` 的类型（列表 `[X]`），或一步经过不整个套用它的接点，而位置要的类型或实现在 `X` 上成立时（接点的情形：在这一步给出的值上，按接点的签名），提示写出 `X`：
  - `write (else D X)`
  - `write (F X), X one T of it`，`T` 是 `F` 取的值的类型，不知道时写 `one value`。不写函数的名字：哪个函数取出值由程序定，`(index 0)`、`(list.index i r)` 都是。
- 前一个提示里的函数名是值的类型的类型定义写的 `@default else`（《[和类型、case 和类型定义](sums_cn.md#default)》 第 7 节）；核心不认 `else` 这个名字。
- 类型定义没写 `@default` 的不提示。

<a id="types"></a>
### 1.4 类型

类型照签名检查，报错时附上签名。

- 签名是内置函数的 `extern` 声明；`def` 的签名见《[函数定义](functions_cn.md#result-type)》 第 5 节。
- 函数的调用不按它返回什么来读：给出的类型接不上所在的位置时报错。
- 前面没有步骤给值时，少写参数不是错误：那一步给出函数值（《[求值](evaluation_cn.md#partial)》 第 8 节）。
- 参数本身的错误只报那个错误，内置函数和 `def` 的调用一样。
- 一步拿到没有接点交得给它的值，是那一步的错误（见下；《[求值](evaluation_cn.md#passing)》 第 2 节）。

**参数**

- 表达式里写了给出列表的调用：`(if (list.one 1) id id 3)` 报 `if takes c:num->num here, for c:a->num; (one 1) gives [num], not a num`
- 参数多写了：`inc takes 1 argument; |> gives the last: (inc n:num) num`
- 参数的类型接不上：
  - `f takes r:[text]; 3 gives num`
  - 要的是没有类型参数的类型的一个值时，再说一遍：`inc takes n:num; "a" gives text, not a num`；单独一个名字写成 `is`：`inc takes n:num; l is [num], not a num`
  - 元组：`position 0 of the tuple takes num; "a" gives text, not a num`（`f` 取 `t:(num, num)` 时的 `(f ("a", 1))`）
  - 写出的列表：`element 0 of [...] takes [num?]; 1 gives num`（`x:[[num?]] = [1]`）；别的东西没给出元素的类型时，元素有两种类型：`element 1 of [...] is a text, where element 0 makes it a [num]`（`[1, "a"]`，《[词法和语法](syntax_cn.md#literals)》 第 8 节）
- 函数类型的位置上那一步接不上（《[元组](tuples_cn.md#syntax)》 第 1 节）：`position 0 of the tuple takes num->num; show is a->text`
  - 给出的要作转换才接得上时也是：`position 0 of the tuple takes num->[num]; id is a->a`
- 函数值交给取函数值的参数时接不上那个函数类型（《[函数定义](functions_cn.md#function-values)》 第 8 节）：`ap takes f:(num->num)->num; inc is num->num`；`under` 取两个数时，`l |> (filter under)` 报 `filter takes c:num->num here, for c:a->num; under is num->num->num`
- 什么都不缺的写法给出的函数不是要的那个，要的函数的结果是函数时也一样（《[函数定义](functions_cn.md#three-cases)》 第 2.2 节）：`if takes q:num->(num->num) here, for q:a->b; (mk 2) gives num->num: for a function that gives it, write (def (NAME x) (mk 2))`
- 没写类型的参数被调用时写的参数个数和别的用处要的不同（《[函数定义](functions_cn.md#untyped-params)》 第 2.3 节）：`f is called with 1 argument and goes where num->num->num is taken: write f:TYPE`
- 在取几个参数的函数的地方给了只取一个参数、给出函数的函数（《[函数定义](functions_cn.md#function-values)》 第 8 节）：`t2 takes g:num->num->num; mk is num->(num->num)`；`f holds num->num->num; (if 1 add add) gives a->b: write f:num->(num->num)`
- 在要一个参数的函数的地方写了缺几个参数的调用，或单独写了几个参数的函数，而没有东西说出给它的值的类型（《[函数定义](functions_cn.md#several-lacking)》 第 2.2 节）：`ap takes f:a->b; add lacks 2 parameters, and nothing tells whether it is given (num, num) or num: write x:TYPE`
- 写在取一个参数的函数的地方的东西读给那个函数的值，其中不收这个值的一步是错误（《[函数定义](functions_cn.md#three-cases)》 第 2.2 节）：`under`、`add` 取两个数时，`3 |> (print under)`、`3 |> (two add)` 报 `under takes (k:num, n:num); here it gets a num: (under k:num n:num) num`、`add takes (k:num, n:num); here it gets a num: ...`
- 管线给出的类型接不上所在的位置：
  - 值参数 `i:num` 的实参：`(list.index (l |> (union id)) l)` 报 `index takes i:num; (l |> (union id)) gives [num], not a num`
  - 重新定义的函数体以数结束而原来的给出文本：`the body gives num, where its definition before gives text`
- 一个值交给两个要不同类型的地方：
  - 写出类型能解决时：`g goes where inc takes n:num and where twice takes g:[num]: write g:TYPE`
  - 要写的类型里有类型变量时，提示把它们写成 `_`（《[求值](evaluation_cn.md#pending-types)》 第 3.5 节）：`... write t:TYPE, as in t:(tree _), with _ for a part the check infers`；参数调用时写的参数个数不同的提示也这样
  - 没有一个类型两处都行时，不说要写类型：`(def (f r) (lbl r (inc r)))`，`lbl` 的第一个参数是文本，报 `r goes where lbl takes n:text and where inc takes n:num`
- 拆开绑定的值不是元组，或名字个数和位置个数不同（《[元组](tuples_cn.md#reading)》 第 2、3 节）。

**接点**

- 接点处选不出唯一的定义（《[求值](evaluation_cn.md#choosing)》 第 3.2 节）：`id gets [num] by @junction apply and @junction map alike: write (id X), X the whole [num]`
- 几个同样近的 `@convert` 一样具体：`@convert A and B each turn G into P: keep one`
- 声明处是类型变量的位置给了别的类型的值，那里不经 `@convert`（《[求值](evaluation_cn.md#convert)》 第 3.3 节）：`s2 takes y:num? here, for y:a; 1 gives num: write a value of type num?`
- 读值的表达式里，没有接点交得出一个给得了所有调用的值（《[求值](evaluation_cn.md#reading-expressions)》 第 3.4 节）：`in pair + inc: pair takes (num, num), inc takes num; here it gets (num, num), which no @junction makes a value that goes to all of them`
- 没有东西说出一个参数的类型，而交给它的实参有两种读法（《[求值](evaluation_cn.md#pending-types)》 第 3.5 节）：`(def (h p) 5 |> (p inc))` 报 `def (h p): nothing tells whether p takes a value or a function, and inc is read in another way for each: write p:TYPE`；两种读法下 `p` 要的都是函数时，如 `(def (h p) (p (p inc)))`，报 `def (h p): p takes a function, and nothing tells whether (p inc) is that function or what it gives: write p:TYPE`
- 只有写在实参里面的用法说出它的读法要看的类型（同一节）：`(def (tk2 g:(num->num)->(num->num)) (g inc) |> 0)` 之后，`(def (h p:(num->num)->num q) (p ((q inc) |> w = (tk2 q) |> id)))` 报 `def (h p q): nothing outside ((q inc) |> w = (tk2 q) |> id) tells the type of q, which says how it is read: write q:TYPE`；报哪个参数、什么时候改报找到的错误，见同一节
- 把找到的参数类型全部一起写出来会改变函数体怎么读（《[函数定义](functions_cn.md#untyped-params)》 第 2.3 节）：
  - 当值读的参数是函数：`(def (f p g) g |> p |> (print p))` 报 `p is a->b by its other uses, and with that type written it would be called here on the value before it: write p:_->_ for that, or give p where a function is taken, for the one it holds`；`(def (tk g:num->num) (g 1))` 之后，`(def @inline (z x) x |> tk)` 报 `x is num->num by its other uses, and with that type written it would be called here on the value at the call: write x:num->num for that, or x:_ for the function it holds`
  - 实参会成为函数的函数体：`(def (kk g) g)` 之后，`(def (z p n) (p (kk n)) + (n 1))` 报 `with n:num->_ written, the type found for it, p takes a function, and nothing tells whether (kk n) is that function or what it gives: write p:TYPE and n:num->_`
  - 会读调用处的值：`(def (ap f x) (f x))`、`xs = (list.one 1)` 之后，`(def @inline (z x g) (case (some v) xs none (list.map (ap id 5) (union g x)) (g (g (id)))))` 报 `with g:[_->_]->[_->_] written, the type found for it, id reads the value at the call: write it`；参数里的调用要等参数写成取列表的类型才读调用处的值时也一样：`(def (mk n:num) (add n))` 之后，`(def @inline (z x) (x mk) |> (x empty))` 里的 `mk` 报 `with x:[num->(num->num)]->_ written, the type found for it, mk reads the value at the call: write it`，写上类型后身体会出错时也报这一条
  - 结合处会有几个选择：`(def (f p:[num]->[num] g) g |> id |> p)` 报 `with g:[num] written, the type found for it, id gets [num] by @junction apply and @junction map alike: write (id X), X the whole [num]`
- **一步不收交给它的值**：错误在那一步，不管它后面是什么，写出这一步和那个值。对每种函数、每个位置都是这一条规则：顶层、函数体、实参、右边、写在取函数的地方的东西：
  - `1 |> (assert 1)` 报 `assert takes msg:text; here it gets a num: (assert c:num msg:text)`
  - `"a" |> (add 1)` 报 `add takes n:num; here it gets a text: (add k:num n:num) num`；运算符报 `id + 1 takes num; here it gets a text`；函数变量报 `f takes num; here it gets a text`；剩下几个参数时报 `add takes (k:num, n:num); here it gets a text: ...`
  - 签名里类型没定的参数，写它在这个调用里的类型：`if takes x:num; here it gets [text]: (if c:a->num p:a->b q:a->b x:a) b`
  - 报第一个这样的步骤：`"a" |> inc |> inc`；后面一步不读值也不改变它：`"a" |> inc |> 2`
- **值接得上、但没有接点**：值是这一步收的类型、或者根本看不到任何 `@junction` 时，报错说值接得上、没有 `@junction` 交它。写了 `(import @qualified std.flow)` 和 `(def (g n:num) n)`、又没有接点定义时，`3 |> g` 报 `g takes n:num; the value before it, a num, fits, but no @junction here hands it on: define or import one, as in (def @junction (apply step x) (step x)); @junction flow.apply would fit, but std.flow is imported only with @qualified: write (import std.flow)`，`3 |> id + 1` 报 `id + 1 takes num; the value before it, a num, fits, but no @junction here hands it on: ...`，`(list.filter (id == 2) xs)` 报 `id == 2 takes num; the value before it, a num, fits, but no @junction here hands it on: ...`。
- **有一个接得上，但在这里不起作用**（《[名字和模块](modules_cn.md#import)》 第 3 节）：读入的模块里有一个 `@junction` 或 `@convert`，用上它这一处就对，它却在这个模块里不起作用时，报错末尾写出它的全名、它为什么不起作用和该写什么。带上它再检查一遍，到这一处为止没有错误时才写出它。
  - 没有导出：`inc takes n:num; the value before it, a num, fits, but no @junction here hands it on: ...; @junction m.apply would fit, but m does not export it: write @export on it`
  - 它的模块没有打开：`len takes l:[num]; 3 gives num; @convert m.one would fit, but m is imported only with @qualified: write (import m)`；还有 `m is imported only by other modules: write (import m)`
  - 一个不够时：`@junction m.apply and @convert m.one would fit together, but m does not export them: write @export on each`
- 那一步是没有上一步输出的调用时，写出为什么没有：`(the program starts with no previous output)`、`(the body starts with no previous output)`。
  - 作程序的值、递归或重定义的 `def` 的函数体的结果时同样写出：`the program writes its value, and inc is num->num (the program starts with no previous output): function values have no show`

**列表和 `X?` 给了要 `X` 的地方**

- 要数的地方给了列表：`(l |> inc) + 1` 报 `(l |> inc) + 1 has operands of two types: [num] and num: write (inc X), X one num of [num]`
- `X?` 给了要 `X` 的地方（运算符的操作数、条件、别的参数；《[求值](evaluation_cn.md#convert)》 第 3.3 节）：`inc takes n:num; o is num?, not a num: write (else D o)`, `o + 1 has operands of two types: num? and num: write (else D o)`
  - 有类型的变量的右边：`keep holds num, so it cannot be bound to num?: o is num?: write (else D o)`

**函数值和没有结果的函数**

- 程序开头没有上一步的输出、函数值写在要别的类型的地方：`inc + 1` 报 `+ needs a num; inc is num->num (the program starts with no previous output)`
  - 导入的模块的语句里写 `(module m starts with no previous output)`（《[求值](evaluation_cn.md#top-level)》 第 6 节）。
- 没有结果的函数的完整调用写在要值的地方，`print` 的参数也算：
  - `print gives no value, where id takes x:a`
  - `(print (say 1))` 报 `say gives no value, where print takes x:a...`
  - 变量的右边：`print gives no value, where y is bound`
- 没有结果的函数的函数值交给参数：`print is a function without a result, which is no value, where id takes x:a`
- 绑定到变量，在 `(def @inline (tell k) (print inc k))` 之后：`t = (tell 1)` 报 `t = (tell 1): (tell 1) gives a function without a result, which is no value (the program starts with no previous output), where t is bound`；元组的位置：`(1, (tell 1))` 报 `(tell 1) gives a function without a result, which is no value (the program starts with no previous output), where a position of the tuple takes a value`；值参数：`(id (assert 1))` 报 `(assert 1) gives a function without a result, which is no value (the program starts with no previous output), where id takes x:a`

- 没有值的步骤（比如没有上一步输出的赋值）写在要值的地方：`(print (x = 3))` 报 `x = 3 gives no value, where print takes x:a...`；在元组里报 `x = 3 gives no value, where a position of the tuple takes a value`
- 函数体没有值而前一个定义有，或者反过来：`def (g n): the body gives num, where its definition before gives no value`

**操作数**

- `==`、`!=` 两边的类型不同：`"x" == 3 compares text and num`
  - 一边是 `X?`、另一边是 `X` 时提示写出 `X`：`o == 3 compares num? and num: write (else D o)`
- 别的运算符的两个操作数类型不同：`1 + "x" has operands of two types: num and text`
- 给的是没有后缀的数、有后缀给出要的类型时，这些报错都说出它：`x holds u8, so it cannot be bound to num: 3 gives num; write 3u8`、`f takes v:u8; 3 gives num, not a u8; write 3u8`、`1i32 + 1 has operands of two types: i32 and num; write 1i32`
- 参数不收字面量 0（`@nonzero`，《[标准库](std_cn.md#declarations)》 第 1 节），如整数的 `/`、`%` 的除数：`x / 0: / takes no literal 0 as its divisor`、`(every 0 g): every takes no literal 0 as its n`

**外部类型的类型参数**（《[值、类型和管线](pipeline_cn.md#foreign)》 第 4 节）

- 类型参数个数和登记的不同：
  - `(def (f x:(array num num)) x)` 报 `type (array num num) of parameter x: array has 1 type parameter, as in (array a); found (array num num)`
  - `num has no type parameters; found (num num)`

<a id="assignment"></a>
### 1.5 赋值

什么能赋值，赋值的右边要给出什么类型（《[变量与作用域](variables_cn.md#assignment-rhs)》 第 6 节）。

- 给函数、参数赋值。
- 全局变量的右边不是它的类型：
  - `keep = (l |> inc)` 报 `keep holds num, so it cannot be bound to [num]: (l |> inc) gives [num]`
  - `s = 8` 报 `s holds text, so it cannot be bound to num: 8 gives num`
  - `keep = ns` 报 `keep holds num, so it cannot be bound to [num]: ns is [num]`
- 局部变量再绑定时：
  - 右边的类型和前面的不同：`n holds num?, so it cannot be bound to [num]: (union id) gives [num]`。第一次绑定和用法都说不出类型、后面绑定的是两种类型时：`t is bound to num and to num?: write t:TYPE where it is bound first`（《[变量与作用域](variables_cn.md#locals)》 第 5 节）。
  - 给它写了别的类型：`h:num->num = inc |> h:text->num = 3` 报 `h holds num->num, so it cannot be bound to text->num`，`x:num = 3 |> x:text = "a"` 报 `x holds num, so it cannot be bound to text`；全局变量也一样（`keep:text = "a"`）
  - 值变量和函数变量互换：`f is a function variable, so it cannot hold the value 3 gives`
- 值不是给名字写的类型（《[变量与作用域](variables_cn.md#typed-names)》 第 8 节）：`x:num = "a"` 报 `x holds num, so it cannot be bound to text: "a" gives text`，`(a:num, b) = ("a", 1)` 报 `position 0 of the tuple takes num; "a" gives text, not a num`，对 `text?` 的分支 `(some v:num)` 报 `v holds num; the value it is bound to is text`；不是类型的名字报 `x:foo = 3: unknown type foo; known: ...`
- 绑定到函数变量的不是它的类型的函数：`(def (mk n:num) (add n))` 之后，`h:num->num = (mk id)` 报 `h holds num->num; on the num it is given, (mk id) gives num->num, not a num`（里面有调用缺参数，所以它是 `h` 的函数体），`h:text->num = (mk 2)` 报 `h holds text->num; (mk 2) gives num->num`
- 函数变量的值给它所在的运行的局部变量赋值（《[函数定义](functions_cn.md#function-values)》 第 8 节）：`c = l |> g:[num]->[num] = (c = (union c id) |> id)` 报 `the program binds g to a function value that assigns c, a variable of the run where g is bound: ...`
- 值变量存的是函数值：`h = inc` 报 `inc gives num->num, a function value: a variable holds one where a function type is written for it, as in h:num->num = ...`；`(h, k) = (f, 2)` 报 `position 0 of (f, 2) gives num->num, a function value: a variable holds one where a function type is written for it, as in (h:num->num, k) = (f, 2)`。类型里的类型变量写成 `_`，所以报错里的写法可以照抄：`as in q:num->_ = ...`（《[词法和语法](syntax_cn.md#inferred-parts)》 第 4 节）
- 条件里写了 `=`（`(if (id = 3) ...)`）：`an assignment is a step; compare with ==`

<a id="definitions"></a>
### 1.6 定义：def、@junction、@convert、extern、foreign

定义函数、接点、转换、内置函数和外部类型的项里的错误。

**`def`**（《[函数定义](functions_cn.md)》）

- `def` 名和变量、函数同名。
- 重新定义 `def` 时签名不同；带不带 `@inline` 的定义互相替换（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）。
- 未知的属性、类型。
- 运算符名的 `def` 没有它的模块写在它之前的声明，`(infix ...)`，写 `@prefix` 的 `(prefix ...)`：`def (~~ a b): no (infix ...) of module program declares ~~ before it; a function with an operator name needs one`（《[函数定义](functions_cn.md#def)》 第 1 节）。`extern` 和 trait 的方法也一样。
- 运算符名的 `def` 不是恰好两个参数（写 `@prefix` 的不是恰好一个）（《[函数定义](functions_cn.md#def)》 第 1 节）。
- `@prefix` 写在不是运算符名的 `def` 上，或和 `@junction`、`@convert` 同写。
- `@export` 写在既不是 `@junction` 也不是 `@convert` 的 `def` 上：`def @export: only a @junction or a @convert def is exported; an importer calls any other def by its name, so leave out @export`
- `@convert` 的 `def` 用运算符名：`def @convert (^^ ...): a @convert def is no operator, so its name is letters, digits and _`（《[函数定义](functions_cn.md#def)》 第 1 节）。
- 参数是语言的词，或重复。
- 参数用作两种类型，比如既作数又作函数。

**`@inline`**（《[函数定义](functions_cn.md#inline)》 第 4 节）

- `@inline` 函数和别的 `def` 一样在定义处检查，调用按它的签名检查。
- 展开调用不报错。

**`@junction` 和 `@convert`**（《[函数定义](functions_cn.md#junction-defs)》 第 10 节）

- 参数个数不对；没有函数体。
- 和 `@inline` 或彼此同写。
- 下一步推出的不是函数。
- `@convert` 的两个类型最外层的构造相同，比如 `[num]` 和 `[text]`（《[求值](evaluation_cn.md#convert)》 第 3.3 节）。
- 按名字调用，也包括调用自己：`unknown name j`
- 再次定义时去掉了原有的 `@export`（《[函数定义](functions_cn.md#junction-defs)》 第 10 节）。
- 读完程序后：在一个模块里都起作用的两个定义的类型相交而谁也不比谁具体、也没有第三个定义正好是交；或两个的类型一样。

**`extern`、`foreign` 和 `@default`**

- `extern`、`foreign` 写在语言和宿主登记的源以外。
- 名字不是 Rust 名字（运算符名）的 `extern` 没写 `@rust PATH`：`extern @prefix !: ! is no Rust name: write @rust PATH`；由 `install` 报（《[名字和模块](modules_cn.md#registered-only)》 第 7 节）。
- 类型的 `@default` 写在不是一个参数的类型定义上，或写两次（《[和类型、case 和类型定义](sums_cn.md#default)》 第 7 节）。

<a id="traits"></a>
### 1.7 trait 和实现

trait、实现和约束里的错误，以及 std 的 `eq`、`ord`、`plus`、`arith`、`show` 的错误（《[trait 和实现](traits_cn.md#errors)》 第 6 节）。

**trait**

- trait 的头不是一个参数（不带模块的名字）；trait 名带模块。
- 方法签名里有 trait 的参数以外的类型变量或未知的类型；参数写成 `x:a...`；方法的属性不是 `@pure`；方法名重复。
- trait 名和类型定义同名；trait 在之后的源文本里再定义时写得不一样；`impl` 在那里再定义时 `@structural` 不一样，或方法比以前要求多。
- 方法和本模块的函数、变量、`def`、标签同名；重新定义方法。
- 未知的 trait。
- 程序里写 `where`。

**实现**

- `impl` 的类型不是构造子带不同的参数。
- `impl` 写在 trait 和类型以外的模块。
- 一个类型两个实现。
- 缺方法、多方法、方法写两次。
- 方法的 `def` 带属性或参数个数不对。
- 函数体把类型的参数定成具体的类型。
- `@pure` 的方法的实现不纯。

**调用处**

- 调用处没有实现（也包括函数类型）。
- 要的实现落在定不下的类型上（歧义，没有例外）。
- 重新定义的 `def` 多要约束。

**std 的 `eq`、`ord`、`plus`、`arith`、`show`**（《[trait 和实现](traits_cn.md#builtin-traits)》 第 7 节）

| 在哪里 | 类型要有 |
|---|---|
| 比较的值：`==`、`!=`、`distinct`、`same`、`first` | `eq` |
| `< > <= >=` 的操作数 | `ord` |
| `+` 的操作数 | `plus` |
| `- * / %` 的操作数 | `arith` |
| `& \| ^ << >> ~` 的操作数 | `bitwise` |
| `print` 的参数、程序的值 | `show` |

- 函数值和含函数值的值都没有这些（《[函数定义](functions_cn.md#function-values)》 第 8 节）；经过类型变量的 `(f inc)` 也报。
- 类型定不下：`(print (empty |> distinct))`、`(print none)`。

报错：

- `(a 1) == (a 1): t has no eq: write (impl (eq t) ...)`
- `(list.one (a 1)) |> distinct` 报 `distinct: t has no eq: write (impl (eq t) ...)`
- `(a 1) < (a 1): t has no ord: write (impl (ord t) ...)`；`(a 1) > (a 1)` 同样报 `(a 1) > (a 1)`
- `print writes inc: num->num has no show: function values have no impls`
- `the program writes its value, and inc is num->num (the program starts with no previous output): function values have no show`

**`@derive`**（《[trait 和实现](traits_cn.md#derive)》 第 8 节）

- `@derive` 的 trait 不是 `eq`、`ord`、`show`。
- 写两次。
- 带的类型没有实现。

<a id="sums"></a>
### 1.8 和类型、类型定义和 case

和类型、类型定义、标签和 `case` 里的错误（《[和类型、case 和类型定义](sums_cn.md)》）。

**和类型**

- 和里没有标签；标签重复；`<...>` 写在类型定义的右边以外的地方。

**类型定义**

- 类型定义的右边不是和 `<...>`（别的类型、别的类型定义的名字）。
- 参数不是各不相同、不带模块的名字。
- 右边有未知的类型；参数个数不对。
- 和外部类型同名；一个模块里之后的源文本再定义时写得不一样；名字带模块。
- 递归不在和里；递归的参数不是它自己的参数；递归类型没有有限的值。

**标签**

- 标签和本模块的函数、变量、`def` 或别的标签同名。
- 重新定义标签。

**字段**（《[和类型、case 和类型定义](sums_cn.md#fields)》 第 8 节）

- 定义只给标签带的一部分位置写名字，或两个位置同名；别的元组类型里写名字。
- 造值时少写一个字段、一个写两次、写了标签没有的；给没有名字、带的也不是函数的标签写没有类型有的字段。
- 一个值或模式里混用字段和位置；字段没写 `.`。
- 模式里写了标签没有的字段，或一个写两次。
- 取字段 `.FIELD` 或换字段 `(.FIELD = VALUE)` 时，看得见的类型都没有它；几个类型有它又说不出是哪个，或它的用法和哪个都不合；它的类型只有一部分标签有它，或各标签里类型不同；`.TYPE.FIELD` 的类型看不见或没有这个字段。
- 一步里换的字段没有一个类型都有，或一个字段换两次；有一部分没写字段；没写在括号里；值的类型和字段的不同，或前一步给出的是别的类型。
- 对参数或变量 `a` 写 `a.FIELD`；`.FIELD` 紧接在一个值后面，`(f x).FIELD`。
- 字段的 `.` 前面紧接着符号，`|>.x`、`1,.x`，又不是运算符。

**`case`**

- 分支写法不对。
- 标签不是它那个地方拆的类型定义的（别的类型定义的同名标签也是）；不是元组的地方写了元组的模式，或位置个数不同。
- 没写全也没有 `_`；没有值会到的分支；`_` 不在最后；只有 `_`。
- 不带值的标签写了绑定；`_` 写了类型。
- 分支给出的类型不同；一部分分支不给出值。
- 拆的值接不上。

<a id="definite-assignment"></a>
### 1.9 局部变量的明确赋值

读局部变量前要有**一定**先执行的、绑定它的赋值（明确赋值，规则只按结构定，《[变量与作用域](variables_cn.md#locals)》 第 5 节）。

- 值变量和函数变量都是，写在哪里都一样。
- 报错：`reads variable t where it may be unbound: bind it (t = ...) before the read, not in an argument of a call`
- 这只报这一项里有赋值绑定的名字。
- 这一项里哪里也不绑定、也不是任何名字的名字，写在任何位置都报 `unknown name foo`（《[函数定义](functions_cn.md#calls-closures)》 第 3 节）。

<a id="reading"></a>
### 1.10 读入

不照文法（《[词法和语法](syntax_cn.md#grammar)》 第 3 节）读得通的项在读停下的地方报错。词法错误和数、字面量的错误列在《[词法和语法](syntax_cn.md#lexical)》 第 1、8 节。

- 项后面跟的东西或项的结尾：`unexpected ( after the pipeline`（一行两个项）、`expected ), found .`、`expected a name or (, found ]`
- 括号：`unclosed form: (print (1`，在第一个没收尾的括号处，写出那一行从它开始的部分；`unexpected ): it closes no (`，在那个 `)` 处。它们和没收尾的字符串一样，是把文本分成项时发现的，所以先于这个文本的其他错误报告，每个命令、每个文件都给出位置，`install` 和 `check` 读的登记的源也是（`toy/sym.tn:8:1: ...`）
- 步骤和元组：`expected = after x:num, found 3`、`expected , or ) in a tuple, found 3`、`expected an expression, found )`
- 括号字面量（《[词法和语法](syntax_cn.md#literals)》 第 8 节）：`expected , or ] in [...], found 2`、`an element of [...] is a value, not an assignment: x = ...`、`an element of [...] is one value or step: write a pipeline in parentheses, as in [(1 |> ...), 1]`、`no (literal "{_}" ...) is visible: {1, 2} has no type`；项的：`(literal "[_ ^ _]" ...): a bracket literal is written "[_]" or "{_}"` 和那里列的其余几条
- `def`：`expected (NAME) after def, found )`、`expected an attribute after @, found 3`、`unknown attribute @foo of def; known: @inline @prefix @junction @convert @export`、`expected a name after (def (, found 3`、`expected a parameter name or ) in (def (f ...), found 3`、`expected a type after :, found )`
- `trait`：`expected (trait [@ATTR] (NAME a) (METHOD PARAM:TYPE ...) RESULT ...), found (`、`expected a trait name after (trait (, found 3`、`expected a parameter or ) in (trait (t ...), found 3`、`expected ( of a signature after (trait, found m`、`expected a parameter NAME:TYPE or ) in (m ...), found 3`、`expected : after x, found )`、`m: @tail: the parameters of a method take no attributes`、`method @prefix (m ...): only an operator's name is written before its operand`
- `impl`：`expected (impl (TRAIT TYPE) (def ...) ...), found num`、`expected a trait name after (impl (, found 3`、`expected a type after the trait, found )`、`expected a type, found 3`、`expected (def (METHOD PARAM ...) BODY) in (impl (eq t)), found junk`
- `type`：`expected (type NAME <...>) or (type (NAME PARAM ...) <...>), found 3`、`unknown attribute @foo of a type; known: @derive @written @default @rust`、`(type (t) ...): a type without parameters is written (type t <...>)`、`expected a type parameter or ) in (type (t ...), found 3`、`expected ) after the type t names, found x`、`expected a trait after @derive, found 3`、`expected the function after @default, found 3`、`@written takes the pattern of a notation in quotes, as in @written "[_]"; found 3`
- 类型：`expected | or > in <...>, found b`、`expected a tag in <...>, found 3`、`expected a type, found ,`、`expected a type argument, found ->`（`(array num->num)`）
- 声明项：`expected (infix left|right|none N SYM ...) or (prefix N SYM ...), N a digit 0-9, found )`；`(literal ...)` 项：`a.b: a suffix is a name without a module`、`(literal integer w zz.f): no module zz`、`(literal integer w io.zz): unknown function io.zz`、`(literal integer zz): unknown type zz; known: ...`
- 把语言的词用作名字（《[词法和语法](syntax_cn.md#call-or-group)》 第 6 节）：`def (case x): case is a word of the language`、`def (f type): parameter type is a word of the language`、`literal = 3: literal is a word of the language, not a variable`、`trait is a word of the language and cannot be assigned`；语言的每个词都这样，`import`、`foreign`、`rust`、`crate` 也在内（`import = 3: import is a word of the language, not a variable`）；`_` 在哪里都不是名字：`_ is a word of the language, which a pattern writes to bind nothing, and no value`、`expected a type name, found _, a word of the language, which is no name`

<a id="runtime"></a>
## 2. 运行时失败

检查通过的程序求值不出错（《[求值](evaluation_cn.md#model)》 第 0 节）；运行时结束一次运行的只有语言之外的失败。

- 错误报在失败的那个调用上，也只报那里（第 0 节）：`assert`，超过运行层数的那个调用，给出错误的库函数的调用；不写出通向它的调用。库的源用 `def` 定义的函数里面的失败，报在程序对那个函数的调用上，同 `extern` 的一样；只有写在那个源里的 `assert` 或别的声明为 `@at` 的函数，报在它自己的位置。

- `assert` 不成立：错误是它的 `msg`。
- 在进程里运行时，递归超过运行设定的层数（默认 2000）：`recursion deeper than 2000 calls in f, the run's limit`
  - 编译成 Rust 的程序不数调用：没有这个错误，深的递归换到新的栈段上继续（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）。
  - 递归不在运行前检查；运行时嵌套的调用多于这次运行设定的层数时报。
  - `def` 在尾位置调用自己不算层（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）。
- 库函数自己失败，如读不了的文本。

编译成 Rust 的程序（《[用 Rust 库：tenonc](tenonc_cn.md)》）在进程里的运行成功的地方给出同样的结果，失败的地方也失败；它的失败不留语言自己的文字：

- `assert` 不成立时写同一行，`msg` 在那个 `assert` 的位置：位置在编译时写进程序。库声明为 `@at` 的函数也这样（《[标准库（std）](std_cn.md#declarations)》 第 1 节）。
- 库函数自己失败时只写库的消息，没有位置，也没有函数名：`invalid digit found in string`。
- 调用不计层数：多深的递归都能运行，栈快用完时换到新的栈段；没有尽头的递归一直运行到系统停下进程。

<a id="warnings"></a>
## 3. 警告

警告不停下程序：程序照常执行。

- 警告怎样写出由运行程序的宿主定。

<a id="library-warnings"></a>
### 3.1 程序自己的模块里的定义

两条警告找出程序自己的模块里没人用的定义。

- 没用到的 `def`：`(def (f p n) ...) is never used: it runs only where a later item calls it`
  - 头的写法和别的消息一样（第 1 节），最后一个参数也写。
- 宿主的代码和任何管线、语句都不读的全局变量：`NAME is defined and never read`
  - 和某个有人读的全局变量相近（按第 3.2 节的距离）时加上 `; did you mean keep?`。
  - 写错的名字（`kep = 3`）由它发现。
- 导入的模块（程序的库，和别处导入的文件）里的定义不做这两条：它们是给导入它的程序用的，用没用到不看导入它的程序写在哪里（《[名字和模块](modules_cn.md#module-statements)》 第 3.1 节）。

<a id="pipeline-warnings"></a>
### 3.2 每条管线和每个 def 的函数体

这几条警告对每个 `def` 的函数体单独检查，对程序自己的顶层语句合在一起检查。

- 顶层语句共用局部变量（`1 |> t = 3 |> (print 1)` 绑定的 `t`、顶层 `(a, b) = ...` 的 `a` 和 `b`、顶层的函数变量），所以当作一个函数体检查：后面任何一条语句读了的变量就算读了。`def` 读不到它们（《[变量与作用域](variables_cn.md#locals)》 第 5 节）。
- 顶层语句的警告不带前缀：`variable t is bound and never read`。
- 会话里（《[REPL](repl_cn.md)》）后面的项可能读一个变量，所以顶层语句不给"绑定了却从不读"，前面的项绑定的变量也什么警告都不给。

**写错的全局变量名**

- 新的局部变量名和某个全局变量只差一两个字母：`f: variable kep is a new local variable; did you mean keep?`；顶层是 `variable kep is a new local variable; did you mean keep?`（`keep = 1` 和 `1 |> kep = 3 |> (print keep)`）
  - 3、4 个字母的名字差 1 个，更长的差 1 或 2 个（编辑距离）。
  - 和"绑定了却从不读"的警告一起给出，用来发现写错的全局变量名。

**没用到的参数**

- 函数体里没用到的参数：`parameter q is never used in the body`
  - 每个函数都一样，没有函数体的 `def` 也是。

**绑定了却从不读**

- 绑定了却从不读的局部变量：`variable t is bound and never read`
  - 也包括作所在序列最后一步的赋值，`@inline` 函数的函数体除外：它对全局变量的赋值在调用处一直有效（《[函数定义](functions_cn.md#inline)》 第 4 节）。
  - `@inline` 函数的调用算作它的参数，再加上函数体的各步，这些步骤并入调用处的序列：函数体以赋值结尾的调用作最后一步，就是那个赋值。下面连赋两次的规则也这样算。
- 死存储：同一层又绑定了一次，中间没读。
  - 调用的参数只按签名算。值参数的实参算执行一次，里面的绑定和外面的比较。
  - 函数参数的实参可能不运行、也可能运行几次，里面的绑定不和外面的比较。所以 `t = id |> (if c (t = id) id)` 这种先存默认值再覆盖的写法不算，`if` 的两支都绑定了 `t`、后面又绑定 `t` 也不算。
- 同一条序列里同一个变量连赋两次，中间只有赋值，也没有读它。
  - 同一个 `@inline` 调用里的两次赋值在那个函数的函数体里报，不在调用处报。

**一个标签也不管的 `_`**

- 没有值会到 `case` 的 `_`：`the branch _ of case takes no value: ...`
  - 顶层的也报。

**丢掉的值**

- 不读上一步输出的一步（`a |> t`、`a |> empty`、`a |> (inc n)`、`a |> (else 0 (index 0 t))`、`a |> (t |> ...)`）丢掉了前一步给出、没人读过的值：`t does not read the previous step's output, which is dropped`
  - 《[求值](evaluation_cn.md#passing)》 第 2 节列出不警告的情况。
  - `@inline` 调用生成的绑定（`g#N`）也不警告。
- 警告写出的那一步里，自己另有这条警告的嵌套的一步写成 `(...)`，所以警告的总长和程序一样是线性的。`1 |> (2 |> (3 |> 4))` 报：
  - `2 |> (...) does not read ...`
  - `3 |> (...) does not read ...`
  - `4 does not read ...`

**顶层和导入的模块**

- 程序的顶层语句做本节除没用到的参数以外的每一条（顶层的语句连成一条序列，同别处的序列）。
- 导入的模块的语句是它自己的一条序列，只做丢掉值的那条。
  - 另外模块的值不出这条序列，所以最后给出、之后没有一步读的值也警告：`5 gives a value nobody reads`。没有值的步骤不报。
  - 这些警告前写 `module M: `（`module m: 2 does not read the previous step's output, which is dropped`），不看导入它的程序写了什么（《[名字和模块](modules_cn.md#module-statements)》 第 3.1 节）。
