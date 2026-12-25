# 词法和语法

另见：名字怎样查找见《[名字和模块](modules_cn.md)》；外部类型和字面量的类型见《[值、类型和管线](pipeline_cn.md#foreign)》 第 4 节。

本文件的例子都在《[求值](evaluation_cn.md#choosing)》 第 3.2 节的那组接点定义之后运行：

```tenon setup
(def @junction (apply step x) (step x))                       # (apply step:a->b x:a) b
(def @junction (map step l) (list.map step l))                # (map step:a->b l:[a]) [b]
(def @junction (each step l) (list.flat_map step l))          # (each step:a->[b] l:[a]) [b]
(def @junction (keep_some step l) (list.filter_map step l))   # (keep_some step:a->b? l:[a]) [b]
(def @convert (some x) (opt.some x))                          # (some x:a) a?
(def @convert (one x) (list.one x))                           # (one x:a) [a]
```

<a id="lexical"></a>
## 1. 词法：名字、符号串、数、浮点数、字符串和记号

源文本由名字、符号串、数、浮点数、字符串和几个别的记号组成。

- 空白只用来分隔。`#` 到行尾是注释。换行分开顶层的项（第 2 节）。
- **名字**以字母或 `_` 开头，只含字母、数字和 `_`：`max_size`、`use_cache`、`x2`、`_x`。单独的 `_` 不是名字：它是语言的词，模式在不绑定的地方写它（第 6 节），类型在由检查推断的部分写它（第 4 节）。名字可以带上它的模块，写成**全名** `MODULE.NAME`（《[名字和模块](modules_cn.md#modules)》 第 2 节），其中模块的前面几段可以省去（《[名字和模块](modules_cn.md#lookup)》 第 4 节）。
- **符号字符**是 `! $ % & * + , - . / : < = > ? @ ^ | ~`。连续的符号字符按一整串读成一个记号，不拆开。一串恰好是下面之一时是语法记号：

  | 记号 | 用处 |
  |---|---|
  | `\|>` | 分开管线的步骤 |
  | `=` | 定义和赋值 |
  | `:` | 写类型 |
  | `,` | 隔开元组的位置和括号字面量的元素 |
  | `@` | 写属性 |
  | `->` | 写函数类型 |
  | `...` | 写取多个实参的参数 |
  | `.` | 紧接在名字前面是字段；单独没有用处 |

- **字段**是 `.` 加紧接着的名字，是一个记号：`.balance`，前面带类型时是 `.account.balance`，中间没有空白（《[和类型、case 和类型定义](sums_cn.md#fields)》 第 8 节）。`.` 旁边有别的符号字符时不自成一串：`|>.x` 是运算符名 `|>.` 和 `x`；写 `|> .x`，还有 `, .x`、`-(.x)`。字段不能紧接在一个值后面：`(f x).b` 是错误，写 `(.b (f x))`。
- 别的串都是**运算符名**：`+`、`==`、`||`、`|`、`+.`、`<=>`、`=-` 各是一个运算符名。所以：
  ```text
  a+b       # 三个词：a、+、b
  !!3       # 运算符名 !! 和 3（错误）；写 !(!3)
  !-a       # !- 和 a；写 !(-a)
  x=-1      # x、=-、1；写 x = -1
  (a,-b)    # ,- 是一个运算符名；写 (a, -b)
  ```
- **数**（整数字面量）：十进制的数字，或 `0x` 之后的十六进制数字（`0x1f`）。紧接着数字的字母或 `_` 开头的部分是**后缀**：`3u8`；以 `a`–`f` 开头的要用 `_` 隔开。不带后缀的数是 `num`（一个 `u64`）。
- **浮点数**（浮点字面量）：十进制的数字、`.`、十进制的数字，小数点两边都要有数字，可以接指数：`1.5`、`2.0e-3`、`1.5_f32`。不带后缀的浮点数是 `f64`。没有负的字面量：`-1.5`、`-1` 是前缀的 `-` 作用上去（第 5 节）。
- **字符串**写在双引号里：`"n is at most 6"`。有四种转义：`\"` 是引号，`\\` 是反斜杠，`\n` 是换行，`\t` 是制表符。它在本行结束；std 给它类型 `text`。
- **三引号**的字符串 `"""..."""` 原样照写，可以跨行：`"""C:\temp\new"""`（[见下](#raw-strings)）。
- `inf`、`nan` 是模块 `std.num` 的 `extern`。
- **括号字面量**在 `[ ]` 或 `{ }` 里写出一个值的各个元素，用逗号隔开：`[1, 2, 3]`、`[]`。它造出什么由它那一对括号的 `(literal ...)` 项给（第 8 节）：std 让 `[...]` 是列表，`[]` 是空列表 `empty`；std 没给 `{...}` 意义。

<details>
<summary>例子</summary>

每行单独运行：

```tenon
(print 0x1f 3u8 1.5e3 2.0e-3 1.5_f32)   # 写出 31 3 1500.0 0.002 1.5
(print "a # b; (c)" "say \"hi\"")       # 写出 a # b; (c) say "hi"
"a\tb\n"                                # "a\tb\n"
x=-1                                    # 错误：=- is no infix operator here: no visible (infix ...) declares it
x = 1_000                               # 错误：1_000: a suffix is a name after the digits, and _ does not group digits
```

</details>

<details>
<summary>细节</summary>

**名字**

- 名字里没有符号字符，所以 `a-b` 是 `a`、`-`、`b` 三个词（`a - b`），`x/2` 是 `x / 2`。
- 全名是用 `.` 连起来的名字，每个 `.` 两边不能有空白：最后一个 `.` 之前的都是模块，最后一段是名字（`a.b.c` 是模块 `a.b` 的 `c`，《[名字和模块](modules_cn.md#modules)》 第 2 节）。
- 名字后面紧接 `::NAME ...` 是一个 **Rust 路径**（`tenon_std::num::add`），一个记号。它只写在登记的源的 `@rust PATH` 和 `(rust MODULE)` 里（《[标准库（std）](std_cn.md#rust-paths)》）。

**符号串和运算符名**

- `(`、`)`、`[`、`]`、`"`、`#` 不是符号字符。
- 运算符名可以带模块：`num.+` 是一个记号（名字、`.`、紧接着的符号串），用法同短名（第 7 节）。
- 名字和符号连写不是一个名字：`(def (add+ x) ...)` 是错误。

**类型位置**

- 类型位置按类型文法读（第 4 节）。
- 类型从符号串里按需要切出 `:`、`<`、`>`、`|`、`?`、`->`、`,`、`...`，所以 `X??` 的 `??`、`a?)`、`(type t <a: num?>)` 的 `?>`、`x:num?->num` 的 `->` 都照类型读。
- 表达式里不切。

**数**

- 数字按进制尽量多读；十六进制数字大小写都行（`0x1F`）。
- `0xff_b8` 是 `0xff` 带后缀 `b8`。
- `_` 可以把后缀隔开；去掉 `_` 之后后缀是一个不带模块的名字。
- 以 `a`–`f`（大小写）开头的后缀要用 `_` 隔开：写 `12_f32`。所以一个后缀在十进制和十六进制后面写法一样。
- 数字之间不能用 `_` 分组：`1_000` 是错误。
- 不带后缀的数是它的类型（std 的 `num`）里的一个数：`9223372036854775807` 最大，再大是读入错误。十六进制时是类型位宽里的各位：`0xffffffffffffffff` 是 -1（第 8 节）。
- 有符号类型的字面量，紧挨在十进制数字前的 `-` 是字面量的一部分，所以最小的数写作 `-9223372036854775808`。别的地方（`-x`、`-(5)`、`-0x5`、`-1.5`、`-1u8`）它是前缀运算符（第 8 节）。
- 数的类型由看得见的 `(literal ...)` 项给（第 8 节）：
  - 不带后缀的是 `(literal integer TYPE)` 的类型（std 的 `num`）；
  - 带后缀的是绑定这个后缀的项给的类型。
- 消息照写的样子写回（`0x1f`、`3u8`）；`print` 写它的值。

**浮点数**

- 别的写法：`0.5`、`3.0`、`007.25`。指数是 `e` 或 `E`，可带 `+`、`-`，再接十进制的数字（`1.5e3`、`2.0e-3`、`1.0E+5`）。
- 这些不是浮点数：
  ```text
  1.       # 数 1 后接 .（错误）
  .5       # 错误
  1e3      # 没有小数点：1 带后缀 e3（错误；写 1_e3）
  1.5e     # e 后面没有数字：e 是后缀的开头（错误；写 1.5_e）
  0x1.5    # 0x 之后不读小数点：0x1 后接 .5
  ```
- 所以浮点数和全名 `MODULE.NAME` 不冲突：模块名不以数字开头。
- 后缀的规则同整数：`1.5_f32`；以 `a`–`f` 开头要 `_`（`1.5f32` 是错误）。
- 不带后缀的浮点数的值是按 IEEE 754 正确舍入读出的 `f64`：
  - 比最小的正数还小的读成 `0.0`；
  - 大过最大的有限值是读入错误。
- 它的类型是 `(literal float TYPE)` 的类型（std 的 `f64`，第 8 节）；带后缀的是 `(literal float SUFFIX MODULE.FN)` 给的类型。
- 消息照写的样子写回（`1.50`、`2.0e-3`）；`print` 写它的值。
- 前缀的 `-` 是 `arith` 的方法（《[表达式](expressions_cn.md#arithmetic)》 第 2 节）。

**字符串**

- 里面的 `#`、括号、空白、`;` 和符号都是字符串的一部分。
- 消息照写的样子写回，带引号和转义，跨行的写成一行里 `"` 的字符串；`print` 写它的内容。
- 字符串字面量的类型由看得见的 `(literal string TYPE MODULE.FN)` 给（第 8 节）；std 的是模块 `std.io` 的 `text`。
- 它和数一样是一项：凡是取一个值的地方都可以写，和参数的类型怎样写无关：
  - 要文本的参数（`assert` 的消息、`print` 的值、`def` 的 `s:text`）；
  - 类型是类型变量或没写类型的参数（`(id "x")`、`(def (f s) s)` 之后的 `(f "y")`）；
  - 列表参数，照接点的规则作成只含它的列表：`(distinct "a")` 给出 `[a]`；
  - 元组的位置、表达式的操作数，或一步、单独一条顶层语句（它的值是这段文本）。
- 接不上所在的位置是检查时的类型错误。

<a id="raw-strings"></a>
**三引号的字符串**

```tenon
usage = """
    usage: tool [--all] FILE
      --all   print "everything"
    path: C:\temp\new
    """
(print usage)
```

- 引号之间照写的样子都是文本：`\`、`"`、`#`、括号和换行。没有转义。换行是 `\n`，源文件用 `\r\n` 时也一样。
- 开头的引号后面、到行尾都是空白时，文本从下一行开始。
- 结尾的引号在它那一行前面只有空白时，文本到上一行的行尾为止，并从文本的每一行开头去掉这些空白（文本就从开头的引号后面开始的，那一行不去）。所以上面的 `usage` 以 `usage:` 开头，第二行以两个空格开头。不以同样的空白开头的一行是错误；空白行可以更短。
- 结尾的引号前面还有别的时，什么也不去掉：`"""a` 接下一行 ` b"""` 是 `"a\n b"`。
- 文本里有三个连着的引号时，用四个或更多的引号写：结尾是第一处连着的、和开头一样多的引号。紧挨在它前面的引号属于文本：`"""say "hi""""` 是 `"say \"hi\""`。
- `""` 是空字符串。以引号开头的文本和空的文本从下一行开始写。
- 别的都和字符串字面量一样：类型相同，也由 `(literal string ...)` 转换。

**`inf`、`nan` 和 `empty`**

- `inf`、`nan` 不是字面量，是模块 `std.num` 的没有参数的 `extern`，给出 `f64` 的 +∞ 和 NaN（《[标准库（std）](std_cn.md#num)》 第 5 节）。`-inf` 是前缀的 `-` 作用在 `inf` 上。
- 名字照一般的规则查找（《[名字和模块](modules_cn.md#lookup)》 第 4 节）：
  - 可以写全名 `num.inf`；
  - 参数可以叫 `inf`，在函数体里就是这个参数；
  - 程序在自己的模块里定义 `inf` 之后，不带模块写的 `inf` 是程序的，std 的写 `num.inf`。
- `print` 和消息都把它写成 `inf`，写成 `num.inf` 的也是。
- 空列表同样是模块 `std.list` 的没有参数的函数 `empty` 给出的值（《[值、类型和管线](pipeline_cn.md#lists)》 第 2 节）；也写作 `[]`。

**其他记号**

- `( )`；和定界符 `[ ] { }`：在类型里括起类型的写法（第 4 节），在表达式里括起括号字面量（第 8 节）。
- 类型的写法只写在类型里：std 的 `[X]` 和 `X?`（第 4 节）；表达式里同样的符号是运算符名。
- `(type NAME ...)` 的右边 `<` `>` 括起和类型，`|` 隔开它的选项，`:` 写选项带的值的类型（`(type (opt a) <none | some: a>)`，《[和类型、case 和类型定义](sums_cn.md#sum-types)》 第 1 节）；别处 `<`、`>` 和 `|` 是运算符名，单独的 `:` 写类型（上表）。
- 别的字符（如 `;`）是错误。

**报错**

- `a name part starts with a letter or _: x.2`
- `!! is no prefix operator here: ...`（`!!3`）
- `a name is letters, digits and _, an operator name only symbols: add+`
- `write 12_f32: a suffix that starts with a-f is separated by _`；浮点数是 `write 1.5_f32: ...`，以及 `write 1_e3: ...`、`write 1.5_e: ...`
- `1_000: a suffix is a name after the digits, and _ does not group digits`
- `0x: 0x is followed by hex digits`：`0x` 后面没有十六进制数字
- `9223372036854775808: number too large; num literals are at most 9223372036854775807`；`-9223372036854775809: number too small; num literals are at least -9223372036854775808`；`0x10000000000000000: number too large; num literals are at most 0xffffffffffffffff in hexadecimal`
- `number too large: 1.0e309; a float without a suffix is at most 1.7976931348623157e308`
- `unexpected . after the pipeline`（`1.`）；`expected a name or (, found .`（`.5`）
- `unknown escape \q in a string: only \", \\, \n and \t are read`：这四种以外的 `\`
- `unclosed string: "abc`：行尾还没收尾的字符串；三引号的到源的结尾还没收尾，报在开头的引号处
- `this line of a text does not start with the white space before its closing """`：三引号的字符串里，一行的缩进比结尾的引号少，或者制表符和空格不一样
- `unclosed form: (print (1`：到源的结尾还没收尾的括号，多个时是第一个
- `unexpected ): it closes no (`：要收尾的项已经收尾，多出来的 `)`
- `1 + "x" has operands of two types: num and text`（`(1 + "x")`）
- `filter takes c:a->num; "x" gives text, not a num`：函数类型的位置上的字符串（`(filter "x" empty)`）
- `unexpected character ';' in pipeline`

</details>

<a id="lines"></a>
## 2. 一行一项

程序按行读：顶层的一项写到行尾为止，项和项之间靠换行分开。

- 一项要跨行只有三种办法：
  - 圆括号或方括号、花括号还没收尾：`(def ...)` 写成多行，读到和开头的 `(` 配对的 `)` 为止，`[1,` 读到它的 `]`；
  - 三引号的字符串还没收尾（第 1 节）；
  - 用 `|>` 接：行尾是 `|>`，或下一行以 `|>` 开头，都接着读下一行；两种都跳过中间的空行和注释。
- `;` 不分项（是错误）。
- 只按圆括号就能收尾每一项时，没收尾的方括号、花括号在写它的地方报错：`(def (f g:[num) g)` 报 `expected ] after a type, found )`，不报没收尾的项。

```text
3
  |> (print "a")
  |> show
```

这是一项：写 `a`，给出文本 `3`（用《[求值](evaluation_cn.md#choosing)》 第 3.2 节的接点）。

<a id="grammar"></a>
## 3. 文法

项、步骤、表达式和类型的文法。

```text
source  := item*                           # 程序（《[程序](program_cn.md#program)》 第 1 节），每项到行尾为止（第 2 节）
item    := def | NAME (':' TYPE)? '=' arg | '(' 'import' '@qualified'? MODULE ')' | literal | typedef | trait | impl | fixity | statement   # NAME 可以是全名 M.n（《[名字和模块](modules_cn.md#modules)》 第 2 节）
MODULE  := NAME ('.' NAME)*                # 模块的名字（《[名字和模块](modules_cn.md#modules)》 第 2 节）
literal := '(' 'literal' ('integer' | 'float') NAME FN? ')' | '(' 'literal' 'string' NAME FN ')' | '(' 'literal' ('"[_]"' | '"{_}"') FN FN ')'   # 绑定字面量（第 8 节）：一个类型，或一个后缀；FN 是转换的函数，全名 MODULE.FN；一对括号的是造出它的值的函数
fixity  := '(' 'infix' ('left' | 'right' | 'none') DIGIT OP+ ')' | '(' 'prefix' DIGIT OP+ ')'   # 运算符的声明（第 7 节）
typedef := '(' 'type' ('@derive' NAME | '@default' NAME)* (NAME | '(' NAME PARAM+ ')') SUM ')'   # 类型定义（《[和类型、case 和类型定义](sums_cn.md#type-definitions)》 第 2 节）；登记的源还可以写 '@written' STRING 和 '@rust' 'Option'
trait   := '(' 'trait' '(' NAME PARAM ')' method+ ')'          # trait（《[trait 和实现](traits_cn.md#trait)》 第 1 节）；PARAM 是不带模块的名字，一个头的参数各不相同
method  := ('@pure' | '@prefix')* '(' (NAME | OP) (NAME ':' TYPE)* ')' TYPE   # 方法的签名，类型里可以写 trait 的参数
impl    := '(' 'impl' '(' NAME HEAD ')' def+ ')'               # 实现（《[trait 和实现](traits_cn.md#impl)》 第 2 节）；登记的源里也可以写 extern
HEAD    := FOREIGN | DEFINED | '(' (FOREIGN | DEFINED) NAME+ ')' | NOTATION   # 不是类型的名字是它的参数，各不相同；这里的 NOTATION 洞里写参数：[a]、a?
statement := program
program := step ('|>' step)*               # 一条序列，给出最后一步给出的值，不管是什么类型
step    := NAME                            # 不带参数的函数（包括 def 定义的），或变量、参数的值（《[函数定义](functions_cn.md#calls-closures)》 第 3 节）
         | READ                            # 取字段的函数（《[和类型、case 和类型定义](sums_cn.md#fields)》 第 8 节）
         | CHANGE                          # 给出前一步的值换了这些字段的值（《[和类型、case 和类型定义](sums_cn.md#fields)》 第 8 节）
         | expr                            # 写出的值：字面量或运算符表达式（《[表达式](expressions_cn.md#operators)》 第 1 节）
         | NAME (':' TYPE)? '=' arg        # 给全局变量赋值：右边是那个变量的类型的值参数的实参；绑定局部变量：右边是一步（《[变量与作用域](variables_cn.md#assignment-rhs)》 第 6 节）；类型和值核对，函数类型绑定函数变量（《[变量与作用域](variables_cn.md#typed-names)》 第 8 节）
         | NAMES '=' arg                   # 拆开元组（《[元组](tuples_cn.md#binding)》 第 3 节）；NAMES := '(' (BIND | NAMES) (',' (BIND | NAMES))+ ')'，BIND := NAME (':' TYPE)? | '_'
         | '(' FUNC arg* last? ')'         # 函数调用（《[函数定义](functions_cn.md#calls-closures)》 第 3 节）
         | '(' program ')'                 # 分组：一条嵌套的序列
         | '(' 'case' (PAT BODY)+ X? ')'   # 按模式拆一个和类型的值或元组（《[和类型、case 和类型定义](sums_cn.md#case)》 第 4 节）；PAT := TAG | '(' TAG P ')' | '(' TAG '(' TAKE (',' TAKE)* ')' ')' | '(' P (',' P)+ ')' | '_'，P := PAT | BIND，TAKE := P '=' FIELD，BODY 和 X 各是一个 arg
last    := NAME | '(' program ')'          # 写出的最后一个参数（《[函数定义](functions_cn.md#calls-closures)》 第 3 节）
expr    := operand (OP operand)*          # 运算符表达式：写成中缀和前缀的调用（《[表达式](expressions_cn.md#operators)》 第 1 节）；先只按字面读成一串，结构由看得见的声明给（第 5、7 节）
operand := OP* atom                        # 紧挨着操作数的运算符是前缀的
atom    := NUM | STRING                    # 字面量
         | arg                             # 操作数：值参数的实参，类型由检查给
arg     := NAME | NUM | STRING | TUPLE     # 实参：名字、字面量、元组（《[元组](tuples_cn.md)》）
         | BRACKET                         # 括号字面量（第 8 节）
         | '(' FUNC arg* last? ')'         # 调用
         | READ                            # 函数值，同函数的名字
         | CHANGE                          # 函数值，或前一步的值换了字段的值
         | '(' TAG '(' FIELD '=' arg (',' FIELD '=' arg)* ')' ')'   # 有这些字段的标签的调用（《[和类型、case 和类型定义](sums_cn.md#fields)》 第 8 节）
         | '(' program ')'                 # 括号里的管线：一条序列，给出最后一步的值
BRACKET := '[' (arg (',' arg)*)? ']' | '{' (arg (',' arg)*)? '}'   # 每个元素是一项，按元组的位置读（第 8 节）
FIELD   := '.' NAME                        # 一个记号，'.' 后面没有空白（第 1 节）
READ    := FIELD | '.' TYPENAME FIELD      # 一个记号；TYPENAME 是类型定义的名字，可以带模块 M.NAME；FUNC 可以是 READ
CHANGE  := '(' READ '=' arg (',' READ '=' arg)* ')'
OP      := 运算符名，可带模块 M.SYM          # 不是保留的符号串的符号串（第 1 节）
def     := '(' 'def' ATTR* '(' (NAME | OP) param* ')' body? ')'    # 定义函数（《[函数定义](functions_cn.md)》）；没有 body 时没有结果
ATTR    := '@inline' | '@prefix' | '@junction' | '@convert' | '@export'   # def 的属性（见下）
param   := NAME | NAME ':' TYPE            # TYPE 见下面的类型（《[函数定义](functions_cn.md#function-values)》 第 8 节）
body    := program                         # 函数体只有一种，结果类型由检查给
TYPE    := FOREIGN | '(' FOREIGN ATYPE+ ')' | DEFINED | '(' DEFINED ATYPE+ ')' | NOTATION | '(' TYPE (',' TYPE)+ ')' | TYPE '->' TYPE | '(' TYPE ')' | '_'   # '_' 是由检查推断的部分（第 4 节），只写在 `param`、绑定名字的 `step` 和 `item`、`BIND` 的类型里
NOTATION := OPEN (TYPE | SYMS)* CLOSE | TYPE SYMS   # 源声明的类型的写法（第 4 节）：封闭的 [X]，或后缀的 X?
SUM     := '<' TAG (':' CARRIED)? ('|' TAG (':' CARRIED)?)* '>'   # 和类型，只写在 typedef 的右边（《[和类型、case 和类型定义](sums_cn.md#sum-types)》 第 1 节）
CARRIED := TYPE | '(' NAME ':' TYPE (',' NAME ':' TYPE)* ')'   # 标签带的值，位置有名字或没有（《[和类型、case 和类型定义](sums_cn.md#fields)》 第 8 节）
ATYPE   := TYPE                            # 外部类型的类型参数（《[值、类型和管线](pipeline_cn.md#foreign)》 第 4 节）：不是 A->B 的类型，函数类型写在括号里
```

<details>
<summary>细节</summary>

**属性**

- `def`：`@inline`、`@junction`、`@convert` 只写一个（《[函数定义](functions_cn.md#junction-defs)》 第 10 节）。`@prefix` 只写在名字是运算符名的 `def` 上，可以和 `@inline` 同写（《[函数定义](functions_cn.md#def)》 第 1 节）。`@export` 只和 `@junction` 或 `@convert` 同写（《[函数定义](functions_cn.md#junction-defs)》 第 10 节）。
- `extern`：`@pure`、`@prefix` 和 `@rust PATH`；名字不是 Rust 名字时必须写 `@rust PATH`，运算符名就不是。参数前可以写 `@tail`、`@closure`、`@mut` 或 `@rust RTYPE`（Rust 类型：带类型实参的 Rust 路径、`&RTYPE`、`[RTYPE]` 或 `dyn PATH`）（《[标准库（std）](std_cn.md#declarations)》 第 1 节，《[标准库（std）](std_cn.md#rust-paths)》）。
- `foreign` 也可以写 `@rust PATH`，登记的源还可以写一项 `(rust MODULE)`。
- `type`：`@derive TRAIT`（《[trait 和实现](traits_cn.md#derive)》 第 8 节）、`@default F`（《[和类型、case 和类型定义](sums_cn.md#type-definitions)》 第 2、7 节）；登记的源里还有 `@written "PATTERN"`（第 4 节）、`@rust Option` 和 `@rust Result`（《[和类型、case 和类型定义](sums_cn.md#type-definitions)》 第 2 节）。
- `foreign`：`@written "PATTERN"`（第 4 节）和 `@clone`。

**嵌套没有限制**

- 程序文本的嵌套深度没有限制：括号、运算符、调用、管线、元组和类型写得套多少层，读、检查、编译和运行它都不会因此栈溢出。
- 有上限的只是运行时嵌套的调用的层数（《[函数定义](functions_cn.md#redefinition-recursion)》 第 6 节）。
- 运行时造出的值也一样：递归的和类型一层层造出的值（列表、元组、树）套得多深，写出、比较、拆开、丢掉和转成 Python 的值都不会因此栈溢出，编译成 Rust 的程序也是。

</details>

<a id="types"></a>
## 4. 类型的写法

每种类型有一种写法；类型变量只写在少数几处。

| 写法 | 类型 |
|---|---|
| `num`、`text`…… | `FOREIGN`：登记的外部类型（std 的 `num`、`text`，和宿主登记的） |
| `(table num text)` | 带类型参数的外部类型，`(FOREIGN A ...)`（《[值、类型和管线](pipeline_cn.md#foreign)》 第 4 节） |
| `maybe`、`(maybe num)` | `DEFINED`：类型定义（`(type (maybe a) <nothing \| just: a>)` 定义的 `maybe`）；带参数的同外部类型那样写 |
| `[X]` | 列表：std 给模块 `std.list` 的外部类型 `array` 的写法，`(array X)` 也能写（《[值、类型和管线](pipeline_cn.md#foreign)》 第 4 节） |
| `X?` | `X` 或 none：std 给模块 `std.opt` 的类型定义 `(opt X)` 的写法（《[值、类型和管线](pipeline_cn.md#opt)》 第 3 节） |
| `A->B->C` | 取两个参数的函数；结果是函数时加括号：`A->(B->C)` |
| `_` | 由检查推断的部分，写在程序绑定的名字的类型里（见下） |

- 名字的类型，不管是参数还是变量，可以是任何程序能写的类型：`x:text?`、`k:num?`、`f:num->num?`。
- 程序里除了类型定义的头、trait 的头和方法的签名、`impl` 的头，不写类型变量：多态的签名和它的约束由推断给出（《[函数定义](functions_cn.md#params)》 第 2 节）。

<a id="inferred-parts"></a>
**由检查推断的部分：`_`**

在程序绑定的名字的类型里，`_` 代表没有写出的一部分：由检查推断它，和整个类型没有写时一样地推断。

- 能写的地方是 `def` 的参数（`g:_->_`）、变量（`f:_->num = inc`、`l:[_] = xs`），以及 `(h:_->_, k) = fs` 和 `case` 的分支（`(cons (x, next:_->_))`）里的名字（《[变量与作用域](variables_cn.md#typed-names)》 第 8 节）。
- `_` 可以代表任何一部分：`_->num`、`_->_->_`、`[_]`、`(num, _)`、`(list _)`、`_?`；也可以代表整个类型，`x:_`。
- 每个 `_` 各是各的：`_->_` 的两部分没有联系，和 `a->b` 一样。在多态的 `def` 里，一部分可以推成类型变量，这是程序写不出来的：存这种类型的函数的名字就靠 `_` 绑定。
- **名字怎么读只看写了什么**，从不看推断出什么：`f:_->_` 是一个参数的函数，`x:_` 是值。

```tenon
(def (ap g:_->_ x:_) (g x))                                    # (ap g:a->b x:a) b
(def (first_of l:[_]) (index 0 l))                             # (first_of l:[a]) a?
f:_->num = (id + 1)                                            # f 是 num->num
(type (lz a) <nil | cons: (a, num->(lz a))>)
(def (rest_of l) (case nil nil (cons (_, next:_->_)) (next 0) l))   # (rest_of l:(lz a)) (lz a)
```

**类型的写法（notation）**

类型的写法是登记的源里的类型在名字之外的写法：std 的 `[X]` 是 `(array X)`，`X?` 是 `(opt X)`。核心自己不带任何写法；它自己读的只有 `->`、元组 `(A, B)` 和和类型 `<...>`。

- 登记的源把它声明在类型自己的项上，外部类型或类型定义都可以：`(foreign @written "[_]" @clone @rust tenon_std::List<$a> (array a) obj)`、`(type @written "_?" @rust Option @default else (opt a) <none | some: a>)`。一个类型至多一种写法。
- 模式是一个字符串。每个洞 `_` 代表一个类型参数，洞从左到右依次对应项里写的参数；洞和参数一样多。
- 其余部分是由符号 `! $ % & * + - / ? ^ ~` 组成的符号串和定界符 `[ ] { }`。不含字母和数字（所以和名字、字面量的后缀不冲突），也不含类型自己写的 `-> , | < > : = @ .`。
- 只有两种形状（没有前缀和中缀的写法）：
  - **封闭的**：开头是开定界符 `[` 或 `{`，结尾是它对应的 `]` 或 `}`，中间是洞和符号串，两个符号串不相邻（`"[_]"`、`"{_ ^ _}"`）。它自己就是一个类型，同名字一样。
  - **后缀的**：一个洞和一个符号串（`"_?"`）。它跟在前面写的类型后面，比 `->` 结合得紧：`num?->num` 是 `(num?)->num`。可以重复：`a??` 是 `(a?)?`。
- 写法只在类型的位置上有效；表达式里同样的符号是运算符。
- 写法对整个安装有效，不按模块分：不管程序导没导入 `list`，`[X]` 都写 std 的列表；程序不能声明写法。

**读和打印**

- 封闭的写法这样读：开定界符，然后是类型和符号串，直到它的闭定界符，整个和封闭的写法逐个比：只有某个写法是 `"{_ ^ _}"` 时，`{num ^ text}` 才读得出。
- 类型后面的符号串若以某个后缀写法的符号开头，就取走这些符号（`a?->b`：先 `?`，再 `->`）。
- 有写法的类型照写法打印，洞里填打印出的参数：`(opt num)` 打印成 `num?`，`(array (opt num))` 打印成 `[num?]`。后缀写法的洞里是函数类型时加括号：`(num->num)?`。
- 打印出的样子读回来是同一个类型；安装时对每种写法检查这一点，洞里分别填类型变量、函数类型和每种写法的类型。
- 报错列出已知类型时，写法排在里面，洞写成 `X`、`Y`……：`..., X?, [X], (A, B) and A->B`。

<details>
<summary>细节</summary>

**类型变量**

- 名字的意思只由定义它的项决定，从不看它怎么拼。在写类型的位置，是看得见的类型（外部类型，或本模块、打开的模块的类型定义、trait）的名字就是那个类型。
- 类型变量、`@pure` 和 `where` 只写在登记的源的 `extern` 声明里（《[标准库（std）](std_cn.md#declarations)》 第 1 节）。在那里和 `impl` 的头里，别的不带模块的名字是这一项的类型变量，不管怎么拼：`a`、`elem`、`key2`。不能写类型变量的地方（程序写的类型）这样的名字是 `unknown type`。
- 类型定义、trait、外部类型的头声明自己的参数：各不相同、不带模块的名字，怎么拼都行（`(type (pair first second) ...)`）。在这一项里参数就是参数，它的名字在别处是看得见的类型时也一样；函数体和方法签名不写别的类型变量。
- 外部类型只在它的模块看得见的地方看得见（《[值、类型和管线](pipeline_cn.md#foreign)》 第 4 节）：宿主在 std 的源不打开的模块里登记了 `(foreign a obj)` 之后，std 的声明里的 `a` 仍是类型变量。
- 签名打印类型变量时依次写 `a` 到 `z`，再 `a1` 到 `z1`、`a2`……，跳过打印处看得见的类型的名字，所以打印出的签名都读得回来。这只是打印时怎么挑新名字；读的时候照上面的规则。
- 类型定义、trait、`impl` 的头里写的参数只在那一项里有意义（《[和类型、case 和类型定义](sums_cn.md#type-definitions)》 第 2 节、《[trait 和实现](traits_cn.md)》）。

**`_` 推断出来之后**

- 签名、`:t` 和报错写推断出的类型。打印 `def` 和绑定时照原样写 `_`，因为函数体是照它读的。
- 类型有几个参数由写法定，不管 `_` 推成什么（《[函数定义](functions_cn.md#function-values)》 第 8 节）：`f:num->_` 是一个参数，结果是函数时它是 `num->(num->num)`，`(f 1)` 是写全的调用，给出那个函数。两个参数的函数写成 `f:num->_->_`。
- 参数 `x:_` 不管写在哪里，都是实参给出的值。单独写在取函数的地方时，它是总给出这个值的函数，没写类型的参数则是要的那个函数（《[函数定义](functions_cn.md#function-params)》 第 2.2 节）。推成函数类型时它存的是函数值（`(def (f x:_) h:num->num->num = x |> (h 3 4))` 是 `(f x:num->num->num) num`），它本身不能调用：`(x 1)` 是错误。变量 `x:_ = ...` 也和没写类型的变量一样：推成函数类型时是错误（《[变量与作用域](variables_cn.md#locals)》 第 5 节）。
- 给写了 `_` 的参数的实参照推断出的类型读，和没写类型的参数一样（《[函数定义](functions_cn.md#function-params)》 第 2.2 节）。
- 没有什么能定下的部分，和没写类型的名字一样报错：在需要那个类型的地方。
- 别处依靠的定义要写出整个类型：`(type ...)`、`(foreign ...)`、`extern`、`trait`、`impl` 的头和 `(literal ...)` 里不能写 `_`。`impl` 里的 `def` 是 `def`，可以写。
- 在名字的位置 `_` 仍然是不绑定，也不写类型：`(a, _:_) = t` 是错误（《[元组](tuples_cn.md#binding)》 第 3 节）。

**报错**

- `_ in a type is a part the check infers, written for a parameter of a def or a variable; a definition writes the whole type`（`(type (t a) <x: _>)`）
- `unknown type bogus of parameter x; known: num f64 u8 u16 u32 u64 i8 i16 i32 f32 text, X?, [X], (A, B) and A->B`：看得见的外部类型按登记的次序列出，std 的 `num f64 u8 u16 u32 u64 i8 i16 i32 f32 text` 之后是宿主登记的，带参数的写成 `(table k v)`；然后按源的顺序列出写法
- `unknown type {num} of parameter x; known: ...`：没有哪种写法写这些定界符和符号
- `expected } after a type, found ]`：封闭的写法以它自己的闭定界符结尾

**安装时的报错**（登记的源的写法，在读任何签名之前读）

| 情形 | 报错 |
|---|---|
| 模式是别的形状 | `w: @written "!_": a notation is closed, between [ ] or { } as in "[_]", or postfix, a hole and symbols as in "_?"` |
| 有字母或数字 | `w: @written "[a]": a notation writes holes _ and symbols, no names or digits` |
| 有类型自己写的符号 | `w: @written "[_ : _]": : is written by types; a notation's symbols are among ! $ % & * + - / ? ^ ~` |
| 洞数和参数数不同 | `w: @written "[_]": it has 1 holes _ for 2 type parameters, one hole each` |
| 两个符号串相邻 | `w: @written "[_ * - _]": two runs of symbols stand side by side; write them as one` |
| 开定界符不在开头、闭定界符不在结尾 | `w: @written "_[_]": [ opens a notation, written first`、`w: @written "[_]_": ] closes a notation, written last` |
| 别的字符 | `w: @written "[(_)]": ( is no part of a notation; it writes holes _, symbols and the delimiters [ ] { }` |
| 一项写两次 `@written` | `a type has @written once` |
| 两个类型同一种写法 | `@written "[_]" is declared on array and on boxed: one type has it` |
| 后缀写法的符号是另一个后缀写法的、或封闭写法里洞后的符号的开头 | `the notations "_?" of opt and "_??" of maybe start alike: ? is read where ?? is written` |
| 打印出的样子读不回来 | `NAME: @written "PATTERN": SHOWN reads back as OTHER`、`NAME: @written "PATTERN": SHOWN does not read back: ERROR` |
| 类型定义的体里写了它自己的写法 | `NAME: the body of a type with a notation does not write it by "PATTERN"` |
| 程序写 `@written` | `maybe: @written is declared by a registered source` |


</details>

<a id="precedence"></a>
## 5. 三层、步骤和表达式

源怎样分成步骤、调用和运算符表达式只看字面，由固定的三层决定。

- 从松到紧有三层，只看字面，固定在语言里：
  1. `|>`：分开它所在括号里的步骤；
  2. 并排写的项：一个函数和它的参数（`(index 0 l)`、`(union a b)`）；
  3. 运算符表达式：几个操作数和运算符写成一串（`n * 3/4 + 1`、`!c`）。这一层里谁先结合由看得见的 `(infix ...)`、`(prefix ...)` 声明给出，0–9 级，大的紧（第 7 节）。
- std 的级别：`||` 1、`&&` 2、`!` 3、比较 4、`+ -` 5、`* / %` 6、前缀的 `-` 7（《[标准库（std）](std_cn.md#num)》 第 5 节）。
- 声明只能在第三层里定级别，改不了三层的关系。所以一段源分成哪几步、每步是哪个调用不随打开的模块变：
  ```text
  (union a b |> c)    # (union a b) |> c
  (filter id > 2)     # (filter (id > 2))
  (index n - 1 l)     # (index (n - 1) l)
  keep = n |> p       # (keep = n) |> p：= 的右边是一项
  ```
- 中缀还是前缀只看位置和空白，不看声明：在两个操作数之间、两边都有空白或两边都没有，是中缀（`a + b`、`a+b`）；紧挨着后面的操作数，是前缀（`-b`、`a * -b`）；只一边有空白（`a- b`、`(- 1)`）是错误。
- 负数跟在调用的另一项后面时写在括号里：`(f 2 (-1))`、`(print (-1.5))`。
- 作为参数的管线如果含 `|>`，要加括号：`(union (a |> b) c)`、`(filter (a |> b))`。

<details>
<summary>例子</summary>

每行单独运行：

```tenon
(print 1 + 2 * 3)    # 写出 7
(print 7 - 2 - 1)    # 写出 4
(print !1 < 2)       # 写出 0：!(1 < 2)
(print (!1) < 2)     # 写出 1
(print 1 !0)         # 写出 1 1
(print 1 -1)         # 错误：1 -1: write 1 - 1 or 1 (-1)
```

</details>

<details>
<summary>细节</summary>

- 和 Haskell 不同：Haskell 里函数应用比运算符紧（`any f > 1` 是 `(any f) > 1`）。

**中缀还是前缀**

- 运算符紧挨着后面的操作数、前面是空白、`(`、`,`、`=`、`|>`、开头或另一个运算符时是前缀（`(-b)`、`!(x == y)`）。
- 前缀的运算符后面有空白（`(- 1)`）是错误。
- 前面是一个操作数、中间有空白、紧挨着后面（`a -b`、`(f a -b)`）：读作并排的两项 `a` 和 `(-b)`。
  - 这个运算符名同时有看得见的中缀声明时，空白是二义的，是错误。
  - 两项不论在哪里都报同样的错：调用的实参之间，包括超出函数所收的实参（`f` 只有一个参数时的 `(f 3 -1)`），以值开头的括号里（`(3 -1)`），元组的一个位置里（`(3, 3 -1)`），赋值的右边之后（`x = 3 -1`），一步之后（`3 -1 |> print`）。
  - 所以只有 `!`（它只有前缀声明）可以这样写：`(filter !(same (main t)))`、`(print 1 !0)`。
  - `(print -1)` 也把 `print` 读作操作数。

**运算符表达式的结构**

一串运算符表达式先读成操作数和运算符的一串，细化时按看得见的声明定结构：

- `(infix left N S)` 左结合，右边的操作数只收级别大于 N 的；
- `right` 右结合；
- `none` 两边都只收大于 N 的，同级连写是错误；
- `(prefix N S)` 的操作数收级别大于 N 的中缀。

```text
!a < b     # !(a < b)
!a && b    # (!a) && b
-a * b     # (-a) * b：std 的前缀 - 是 7 级，比所有中缀都紧
-a < b     # (-a) < b
2 - -1     # 2 - (-1)
```

**步骤和调用**

- 序列的每一步可以是任何 `step`：函数调用、赋值、分组都能接在一起。
- 运算符表达式是写成中缀或前缀的调用，条件和数是同一种东西（《[表达式](expressions_cn.md)》）。
- 一项读成什么只看它要交给的位置的类型是不是函数类型（《[函数定义](functions_cn.md#params)》 第 2 节），不看要不要数或文本。
- 调用、参数和步骤怎么分只看字面，不看签名：`|>` 总是分开它所在的括号里的步骤，括号里 `|>` 前面并排写的几项是一个调用。
- 参数个数就是写了几个，没有可以省略的参数（`(if c p)` 少了 `q`，是函数值）。

**报错**

- `write a - b: an infix operator has space on both sides or neither`（`a- b`）
- `write -1: a prefix operator stands right before its operand`（`(- 1)`）；`write a == b: an infix operator stands between its operands`（`(== 1 2)`，`==` 只有中缀声明）；`~~ is no operator here: no visible (infix ...) or (prefix ...) declares it`（`(~~ 1 2)`，看不到声明）
- `a -b: write a - b or a (-b)`；`1 -1: write 1 - 1 or 1 (-1)`（`(print 1 -1)`）
- `1 < 2 < 3: < does not chain; write parentheses`

</details>

<a id="call-or-group"></a>
## 6. 调用还是分组、保留字和参数个数

`(` 后面紧跟函数名时是调用，否则括号是分组。

- `(inc t)`、`(index 0 l)` 是调用，`(inc + 1)` 是括号里的管线。
- 括号里只有一个名字时就是这个名字：`(inc)` 即 `inc`（《[求值](evaluation_cn.md#model)》 第 0 节）。
- 开头写项的词（`import`、`def`、`extern`、`foreign`、`rust`、`crate`、`type`、`trait`、`impl`、`infix`、`prefix`、`literal`），以及 `case`、`where` 和 `_`，是语言的词，不能用作 `def` 名、变量名和参数名。
- `_` 根本不是名字：变量、参数、函数、类型、类型参数、标签、trait、方法都不能叫 `_`，它也不是值。模式在名字的位置写它，表示不绑定：`case` 的分支 `_`、它的模式里的任何地方（`(TAG _)`、`(TAG (a, _))`）、解构绑定 `(a, _) = t` 的位置。在类型里它代表由检查推断的部分（第 4 节）。
- 内置函数的名字照名字查找的规则（《[名字和模块](modules_cn.md#lookup)》 第 4 节）：同名的 `def` 或全局变量是程序自己模块里的另一个，不带模块写时盖过内置函数；参数或局部变量也可以用这个名字，在看得见它的地方盖过内置函数。
- 运算符名的函数只写成中缀或前缀，不按名字写成调用（`(+ 1 2)` 是错误），也不单独作函数值。

<details>
<summary>细节</summary>

**保留字**

- `literal` 留给字面量的绑定（第 8 节）。
- 顶层项开头的 `(WORD ...)` 按这个词的项读，不管后面写什么：`(import 3)` 是写错的 `import`。
- `left`、`right`、`none` 只在声明项里按位置认，不保留（`none` 照旧是 `opt` 的标签）。

**参数个数**

- 函数单独写在步骤位置、或少写了参数时，缺的参数由接点填入；没有上一步的输出时是剩下参数的函数值，没有接点接得上时是错误（《[求值](evaluation_cn.md#bare-names)》 第 4 节，第 8 节）。
- 多写了参数时按个数报，消息里说最后一个参数可以由 `|>` 给出：
  ```tenon
  (def (inc n:num) n + 1)
  (inc 2 x)     # 错误：inc takes 1 argument; |> gives the last: (inc n:num) num
  ```
- 个数写成 `N arguments`（写 `...` 的参数接任意多个，所以不会过多）；最后一个参数是元组或函数时消息没有后半句。
- 内置函数和 `def` 的调用一样报；参数本身出错时只报那个参数的错误。

**报错**

- `inc takes 1 argument; |> gives the last: (inc n:num) num`
- `f takes 2 arguments: (f x:num t:(num, num)) num`
- `def (case x): case is a word of the language`；`def (f type): parameter type is a word of the language`；`literal = 3: literal is a word of the language, not a variable`；`trait is a word of the language and cannot be assigned`
- `_ is a word of the language, which a pattern writes to bind nothing, and no value`（`(print _)`）；`expected a type name, found _, a word of the language, which is no name`（`(type _ <a | b>)`），项定义的其他名字也这样

</details>

<a id="fixity"></a>
## 7. 运算符的声明

声明项给运算符名定结合和级别。

```text
(infix left|right|none N SYM ...)    # N 是 0–9 的一个数字；SYM 是本模块的运算符名
(prefix N SYM ...)
```

- 给运算符名定结合和级别（第 5 节）；登记的源和程序都能写。
- 它让本模块里这个名字的函数成为运算符：运算符名的函数（`def`、`extern`、trait 的方法）要有它的模块写在它之前的声明，声明的种类决定函数的形状（见下）。
- 中缀写的运算符要有看得见的中缀声明和看得见的同名中缀函数；前缀同理。
- 声明作用于写它的模块和打开那个模块的源。
- 它**写到之后才生效**：本模块的按项在源文本里的位置；打开的模块的声明从 `import` 项起看得见（程序不经 import 就打开的模块从开头起）。

<details>
<summary>例子</summary>

```tenon
(infix left 5 ~~)
(def (~~ a b) a - b)
(print 10 ~~ 3 ~~ 2)     # 写出 5：(10 ~~ 3) ~~ 2
(infix right 5 ^^)
(def (^^ a b) a - b)
(print 10 ^^ 3 ^^ 2)     # 写出 9：10 ^^ (3 ^^ 2)
(prefix 7 ~~)
(def @prefix (~~ a) a + 100)
(print (~~1 ~~ 1))       # 写出 100：(~~1) ~~ 1
```

没有声明时，`(def (~~ a b) a - b)` 是错误 `def (~~ a b): no (infix ...) of module program declares ~~ before it; a function with an operator name needs one`。

</details>

<details>
<summary>细节</summary>

**声明做什么**

- 一个名字是运算符名的函数（`def`、`extern`、trait 的方法）靠它的模块的声明成为运算符：不写 `@prefix` 的靠 `(infix ...)`，恰好取两个操作数；写 `@prefix` 的靠 `(prefix ...)`，恰好取一个（《[函数定义](functions_cn.md#def)》 第 1 节）。没有这个声明，定义是错误。
- 这个声明是它的模块自己的、在定义处起作用的：在本模块里，写在定义之前；定义别的模块的函数时（`(def (m.+. a b) ...)`），是那个模块的。这里看得见的别的模块的声明只声明那个模块的运算符。
- 所以看得见 `num` 的 `+` 的模块不能定义自己的 `+`：它的声明会是第二个看得见的（见下）。不带模块的运算符名不会有歧义。
- `impl` 里的 `def` 按 trait 的方法定形状，不要自己的声明。

**作用于哪里**

- 本模块里看位置，不看读入的次序：一个 `def` 写在声明之前，它的函数体就看不见这个声明，即使依赖分析把它排在后面读。
- 导入的模块整个读完再打开，所以它自己的声明全都看得见。
- `@inline` 的体在定义它的模块里读，展开时不再读，所以按定义处的声明。
- `M.SYM` 写的运算符（`a toy.+. b`）按模块 `M` 的声明，`M` 读入就行，不必打开。
- 声明项里的 `SYM` 不带模块。

**重复**

- 一个源里同一个符号、同一种（中缀或前缀）看得见的声明多于一个是错误，在第二个变得看得见的项（声明项或 `import`）上报。
- 两个打开的模块各声明一次也算。

**打印**

- 打印照打印处看得见的声明加括号（找不到时用函数所在模块的声明）。
- `tenon repl` 的 `:browse` 按源的次序列出每个模块的声明项（《[交互式会话](repl_cn.md)》）。

**报错**

- `def (~~ a b): no (infix ...) of module program declares ~~ before it; a function with an operator name needs one`（`@prefix` 的是 `(prefix ...)`）：运算符名的定义没有声明；只声明了另一种、而它正好取写出的这些操作数时，结尾是 `; it is declared prefix: write @prefix` 或 `; it is declared infix: write it without @prefix`
- `+. is no infix operator here: no visible (infix ...) declares it`（前缀的写 `prefix`）：写它的地方没有声明
- `unknown name +.`：有声明没有函数，照一般的名字查找报
- 报错把前缀运算符的函数写成 `@prefix SYM`，带模块时 `@prefix M.SYM`：`unknown name @prefix ~~`、`ops has no @prefix <+>: ...`；`tenon repl` 里的 `:i @prefix ~~` 也这样写
- `num.!: a declaration names the operators of its own module, without one`
- `+ is declared infix twice here: num (infix left 5) and program (infix left 5)`；模块自己在之后的源文本里照原样再声明一次时，就是已有的那个声明（《[名字和模块](modules_cn.md#define-in-module)》 第 5 节）
- `~~ is written twice in one declaration`：一项里同一个符号写两次

</details>

<a id="literals"></a>
## 8. 字面量的绑定

`(literal ...)` 项给数、浮点数、字符串和括号字面量定类型和值。

```text
(literal integer TYPE)               # 不带后缀的整数的类型：TYPE 的载体是 word
(literal integer SUFFIX MODULE.FN)   # 带后缀 SUFFIX 的整数：FN 转换，类型是 FN 的结果类型
(literal float TYPE)                 # 不带后缀的浮点数的类型：TYPE 的载体是 float
(literal float SUFFIX MODULE.FN)     # 带后缀 SUFFIX 的浮点数：FN 转换，类型是 FN 的结果类型
(literal string TYPE MODULE.FN)      # 字符串：FN 转换，FN 的结果类型是 TYPE
(literal "[_]" MODULE.EMPTY MODULE.PUSH)   # [a, b, ...]：EMPTY 给出空的值，PUSH 把一个元素放到一个值的最后；"{_}" 对应 {a, b, ...}
```

- 核心只认四种字面量：数和浮点数（第 1 节）、字符串和括号字面量。它们的类型和值由库或程序的 `(literal ...)` 项给。
- std 写（模块 `std.num`，《[标准库（std）](std_cn.md#num)》 第 5 节；和模块 `std.io`）：
  - `(literal integer num)`、`(literal float f64)`；
  - `(literal integer u8 num.u8_literal)` 等七个整数类型的后缀，和 `(literal float f32 num.f32_literal)`；
  - `(literal string text io.of_literal)`；
  - `(literal "[_]" list.empty list.push)`（模块 `std.list`，《[标准库（std）](std_cn.md#list)》 第 3 节），所以 `[1, 2]` 是列表；它不绑定 `"{_}"`。
- 不带后缀的数和浮点数的值是核心读出的 `TYPE` 的数、`f64`，直接用，不转换（编译时的常数）。
- **有符号类型的整数**，带不带后缀都一样：十进制字面量是类型里的一个数，否则是读入错误；十六进制字面量是类型位宽里的各位，包括符号位（`0xff_i8` 是 -1，`0x100_i8` 是读入错误）。
- **负号**：前缀运算符 `-` 的操作数对紧跟在后面的十进制整数字面量的类型声明了 `@signed` 时（std 对 `num i8 i16 i32` 这样声明），`-` 和数字是一个字面量：`-128i8` 写得出来，`128i8` 和 `-(128i8)` 不行。级别仍是运算符的：结合得更紧的运算符先取数字。
- **带后缀的整数、浮点数和字符串**经 `FN` 转换，`FN` 是登记的源里的 `@pure` 的 `extern`，恰好一个参数，参数标 `@literal`、不写类型：`(extern @pure (of_literal @literal s) text)`。
- 范围由 `FN` 自己查；它给出的错误是读入错误，写在字面量处（`256u8: number too large; u8 literals are at most 255`）。`tenon_lang::rt::int_literal` 照 std 的整数类型那样读数字。
- 绑定的作用范围同运算符的声明（第 7 节）：写它的模块和打开那个模块的源，写到之后才生效。

<details>
<summary>例子</summary>

用 std，每行单独运行：

```tenon
(print 255u8 (-1i8) (-128i8) 0xff_i8)    # 写出 255 -1 -128 -1
(print 256u8)           # 错误：256u8: number too large; u8 literals are at most 255
(print 128i8)           # 错误：128i8: number too large; i8 literals are at most 127
(print 3u7)             # 错误：unknown literal suffix u7 in 3u7
(print [1, 2] ([] + [3]))   # 写出 [1, 2] [3]
{1, 2}                  # 错误：no (literal "{_}" ...) is visible: {1, 2} has no type
```

</details>

<details>
<summary>细节</summary>

**这些项**

- `integer`、`float`、`string` 只在项里按位置认，不是保留字；`literal` 是保留字。

**不带后缀**

- 整数的位宽和符号是 `TYPE` 的 Rust 类型的（宿主这样登记的，《[宿主怎样登记](host_cn.md)》 第 2.1 节；只声明不带代码的库，照它的 `foreign` 项的 Rust 路径）。类型装不下的字面量是检查错误：`u32` 时 `0x100000005` 就是。进程里和编译后一样。
- 整数的类型是 `(literal integer TYPE)` 的 `TYPE`，它的载体必须是 `word`。
- 浮点数的类型是 `(literal float TYPE)` 的 `TYPE`，它的载体必须是 `float`。

**后缀**

- 整数和浮点数的后缀**分开绑定**：`(literal integer t M.FN)` 只绑 `3_t`，`(literal float t M.FN)` 只绑 `1.5_t`。

**转换的函数**

- `FN` 写全名 `MODULE.FN`。
- 宿主的函数收 `&str`：
  - 数是去掉后缀和 `_` 的数字，照写的样子（`"123"`、`"0xff"`、`"2.0e-3"`），负号是字面量的一部分时前面有 `-`（`"-128"`）；没有不带后缀的数的范围限制，`99999999999999999999s` 也读得进来；
  - 字符串是它的文本：转义读过之后的，三引号的是去掉缩进后的各行。
- 字符串的 `FN` 要给出 `TYPE`。
- 一个字面量只有一个类型，所以 `FN` 的结果不带类型变量：那里写了不是类型名的名字就是错误。
- 带 `@literal` 参数的函数程序不能调用，所以字面量的文本在程序里写不出来。

**范围检查**

- 检查读到带后缀的数时就调用 `FN` 一次，装了库的代码时才调用（只声明不带代码的库不调用）。
- 核心写字面量、`: `，再接 `FN` 的信息。所以 `FN` 的信息只说原因，不再写数字。
- 字符串的 `FN` 读入时不调用。

**转换的时刻**

- 程序开始时，在任何一步之前，把程序（连同它读入的库）的所有带后缀的整数、浮点数和字符串字面量按第一次读到的次序各转换一次，存起来。同样的文本和函数只转换一次。
- 读字面量时取存下的值。
- 一个转换失败，程序在开始时就以这个错误结束，即使那个字面量所在的代码不会运行。所以读入时（因为没有代码）没查的错误是运行时错误。
- `tenon repl` 的每一项开始时同样转换。
- 检查时只核对类型，不跑宿主的代码，所以只声明不带代码的库照样能检查和编译成 Rust。

**作用范围**

- 本模块里绑定按项在源文本里的位置生效；打开的模块从 `import` 项起。
- `@inline` 的体按定义处的绑定。
- `tenon repl` 的 `:browse` 在每个模块的声明项里按源的次序列出它的 `(literal ...)` 项。

**括号字面量**

- `[a, b, c]` 是写它的地方看得见的 `(literal "[_]" EMPTY PUSH)` 项造出的值 `(PUSH c (PUSH b (PUSH a EMPTY)))`，元素按次序求值；`[]` 是 `EMPTY`。`{a, b, c}` 一样，用 `"{_}"` 的项。每一对括号都按同样的规则读；核心不认识其中任何一种的类型。
- `EMPTY` 和 `PUSH` 是 `extern`，写成 `MODULE.FN`。`EMPTY` 没有参数，给出某个类型 `T` 的空的值；`PUSH` 是 `(PUSH x:E l:T) T`，元素 `E` 是 `T` 的一个类型变量：std 的 `(push x:a l:[a]) [a]`。它们带的约束同任何调用一样要满足。
- 元素按元组的位置读（《[元组](tuples_cn.md#syntax)》 第 1 节、《[求值](evaluation_cn.md#tuples)》 第 7 节），只是都属于同一个类型 `E`：
  - 每个元素是一项，按赋值的右边读；管线要加括号：`[(x |> f), 1]`；
  - 单写的函数由前一步的值填上，每个元素是同一个值：`3 |> [inc, dbl]` 给出 `[4, 6]`；那个值是列表时，每个元素经接点作用在它上面，所以 `[inc, dbl]` 作用在 `[1, 2]` 上给出 `[[2, 3], [2, 4]]`；
  - 要 `T` 的地方（实参、写了类型的变量、元组类型的一个位置……），每个元素同元组的位置一样，是那个 `T` 的 `E` 的一个位置：值原样或经一个 `@convert` 放进去（《[求值](evaluation_cn.md#convert)》 第 3.3 节），`E` 是函数类型时，按这种位置读函数的方式读。用《[求值](evaluation_cn.md#choosing)》 第 3.2 节的转换，`x:[num?] = [1, none]` 存的是 `[num?]` 类型的 `[1, none]`；
  - 没有东西给出 `T` 时，元素一起说出 `E`，按《[求值](evaluation_cn.md#pending-types)》 第 3.5 节的规则：`(def (pair x) [x, 1])` 是 `(pair x:num) [num]`。
- 别的方式给出的值是一个整体：`xs = [1]` 之后，把 `xs` 给要 `[num?]` 的地方是错误，同元组。
- `:show` 和报错按写法写出括号字面量。
- 程序可以写自己的 `(literal "{_}" ...)` 项，用它读入的模块的 `extern`。

**项的报错**

- `expected (literal integer TYPE), (literal integer SUFFIX MODULE.FN), (literal float TYPE), (literal float SUFFIX MODULE.FN), (literal string TYPE MODULE.FN) or (literal "[_]" MODULE.EMPTY MODULE.PUSH), found (literal real f64)`：别的写法
- `(literal integer text): text is not carried by word, as integer literals without a suffix are`
- `(literal float num): num is not carried by float, as float literals without a suffix are`
- `of_literal: the function that converts literals is written MODULE.FN`（`(literal integer w of_literal)`）
- `(literal integer w io.print): io.print converts no literals: a function that does is a @pure extern with one @literal parameter`
- `(literal string num io.of_literal): io.of_literal gives text, not num`
- `units.tn:4:35: metres: unknown type lenght: the type of a literal has no type variables; did you mean length?`
- `of_literal converts literals; a program does not call it`：名字查找查到这种函数
- `(literal "[_ ^ _]" ...): a bracket literal is written "[_]" or "{_}"`
- `push: the functions that build a bracket literal are written MODULE.FN`
- `(literal "{_}" list.empty list.nothing): unknown function list.nothing: the functions of a bracket literal are externs`
- `(literal "{_}" list.one list.push): list.one is (one x:a) [a]: it takes no parameters and gives the empty value`
- `(literal "{_}" list.empty list.concat): list.concat is (concat x:[a] y:[a]) [a]: it takes an element, of a type variable of the value's type, and a value and gives that value with the element after the others, as (push x:a l:[a]) [a]`
- `(literal "{_}" opt.none list.push): opt.none gives a?, where list.push takes and gives [a]`

**写在字面量处的报错**

这些写在字面量处，同名字查找"用到时才报"：

- `3: integer literals are bound twice here: num (literal integer num) and lits2 (literal integer num)`：一个源里看得见的 `(literal integer TYPE)` 多于一个
- `12s: the literal suffix s is bound twice here: toy (literal integer s toy.sym_of) and lits (literal integer s toy.sym_of)`
- `1.5: float literals are bound twice here: num (literal float f64) and floats2 (literal float f64)`；`string literals are bound twice here`
- `(literal integer w num.u16_literal): the literal suffix w is bound again in module program, and differently: before as (literal integer w num.u8_literal)`：一个模块之后的源文本把一种字面量换个样子再绑定一次；照原样再绑定时，这一项就是已有的那一项（《[名字和模块](modules_cn.md#define-in-module)》 第 5 节）
- `unknown literal suffix u7 in 3u7`：后缀没有看得见的绑定；只有整数的写法绑定 `t` 时也报 `unknown literal suffix t in 1.5_t`
- `no (literal integer ...) is visible: 3 has no type`；浮点数、字符串、括号字面量同样：`no (literal float ...) is visible: 1.5 has no type`、`no (literal string ...) is visible: "abc" has no type`、`no (literal "{_}" ...) is visible: {1, 2} has no type`
- `[1]: "[_]" literals are bound twice here: list (literal "[_]" list.empty list.push) and program (literal "[_]" list.empty list.push)`
- `element 1 of [...] is a text, where element 0 makes it a [num]`：`[1, "a"]`，别的东西没给出元素的类型
- `element 0 of [...] takes [num?]; 1 gives num`：`x:[[num?]] = [1]`，要两次转换
- `an element of [...] is a value, not an assignment: x = ...`；`an element of [...] is one value or step: write a pipeline in parentheses, as in [(1 |> ...), 1]`
- `expected , or ] in [...], found 2`：`[1 2]`

</details>
