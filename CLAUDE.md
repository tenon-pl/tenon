# CLAUDE.md

给在这个仓库里工作的 Claude Code 的指导。细节在文档和代码里：两者和本文不一致时以它们为准。

## 项目

Tenon 是一门嵌入 Rust 程序用的小语言。workspace 有四个成员：`tenon-lang`（根目录：语言、解释器、登记接口、std、命令 `tenon`）、`tenon-rust`（把检查过的程序编译成 Rust，命令 `tenonc`）、`tenon-py`（Python 模块）、`tenon-rust/toy-build`（包 `tenon-rust-toy`，玩具宿主的 `build.rs` 例子，不发布）。

宿主（比如 eggy1）只经由公开接口（`src/lib.rs` 的 `pub use` 行）使用它；这个仓库不认识任何具体的宿主。

去哪里读：`docs/`（README 是索引；`host.md` 讲登记库、IR 和 Rust 后端；还有 `evaluation.md`、`functions.md`、`modules.md`、`std.md`、`traits.md`、`tenonc.md`、`python.md`）。

## 命令

```bash
cargo build
cargo run -- prog.tn                           # `tenon`：运行一个程序（只有 std）；-e SOURCE，- 读标准输入，repl
cargo run -p tenon-rust --bin tenonc -- prog.tn [--ir] [--main]   # 编译成 Rust；还有子命令 `build`、`tenon`、`python`

cargo test --workspace -- --test-threads=8
cargo test --test lang_files eval-junctions.tn # 一组语言文件（过滤条件：文件名的子串）
REMOTE_TEST_HOST=USER@HOST sh scripts/remote-test.sh   # 在远程机上跑整个 workspace；给出别的 cargo test 参数时替换默认参数
python -I scripts/py-tests.py                  # Python 模块（maturin 装进 target/py-venv），只在改了 tenon-py 时跑
python -I scripts/tenon-bench.py [--compiled] [--perf --cpu 2]   # 基准测试（tests/bench）
```

## 结构

按阶段：`src/parse/` → `src/sema/`（展开、类型推导、检查）→ `src/ir/`（降低、单态化、所有权、lint；Rust 后端读的 IR）→ `src/interp/`（把 IR 做成闭包）和 `src/rt.rs`（编译后代码的运行时）；`src/host/`（登记、有类型的宿主函数）、`src/std/`（std，和别的库一样登记）、`src/types/`。`tenon-rust/` 从 IR 写出 Rust；`tenon-py/` 是 Python 模块。

## 必须守住的规则

- 核心不认识任何具体类型：std 和每个宿主都经由 `Library` 登记；能用登记的钩子就不往核心里加代码。不为旧设计留兼容路径。
- 类型在运行前唯一确定；求值不出错，只有检查无法判定的除外（assert、递归层数、库自己的失败）。
- 闭包路径和编译路径行为相同；`tenon-rust/tests/differential.rs` 检查每个通过检查的程序。
- 每条定下来的语言规则随改动一起写进 `docs/`。
- 库特有的行为（缓存键、统计、时限）放在库里，不放进语言核心。
- 一个系列的改动做完再跑一次基准测试。

## 测试

- 语言文件：`tests/lang/*.tn`（std 和玩具宿主 `tests/toy/`；语言的测试写在玩具宿主上）。各段程序用 `# ---` 分开，和 `# expect ...` 行比较；`# expect signature NAME: ...` 检查签名。
- 命令行快照：`tests/golden.rs`（`tests/golden/cases.txt` → `out/`）；IR 快照 `tests/ir.rs`；生成的玩具宿主登记 `tests/toy/registered.rs`（`tenon-rust/tests/registered.rs` 核对）。
- 快照和 expect 行只用 `UPDATE_GOLDEN=1 cargo test --test golden --test lang_files`（以及 `-p tenon-rust --test registered`）重写，不要手改；重写后看 diff。
- 单元测试：`src/tests/`、各个 `#[cfg(test)]` 模块。
