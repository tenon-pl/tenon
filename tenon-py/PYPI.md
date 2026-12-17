# tenon-lang

[Tenon](https://github.com/tenon-pl/tenon), a general-purpose functional language, with its std, run in Python: programs are read, checked and run in the process, and their values are Python values. No dependencies; Python 3.8 or later.

```text
pip install tenon-lang
```

```python
import tenon

tenon.run("1 + 2")                        # 3
tenon.run("[1, 2] + [3]")                 # [1, 2, 3]
tenon.check("(def (f n:num) n)\n1")       # the warnings, a list of texts

p = tenon.Program("(def (dbl n) n * 2)\n(dbl 21)")   # read and checked once
p.value_type                              # "num"
p.run()                                   # 42

tenon.run('1 + "a"')                      # raises tenon.Error, with the message of the command `tenon`
```

- `Session` is an interactive session, fed an item at a time.
- `print` in a program writes to stderr, or to what `output=` gives.

The full description: [Python bindings](https://github.com/tenon-pl/tenon/blob/master/docs/python.md). License: MIT OR Apache-2.0.
