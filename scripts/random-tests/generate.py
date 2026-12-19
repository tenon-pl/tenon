"""Random Tenon programs over a small prelude: half made by type, so that most pass the check,
half without, so that errors and odd readings are met.

A template is the text of an expression with places to fill: <num> an expression of that type (of
TYPES), <it> of the type asked for, <f>, <f2>, <ff> what is written for a parameter of one number, of
two, of one that gives a function,
<apply> a function that applies one of two to what it is given,
<any> an expression of no known type. After the type, ^ says that a value comes from the step before
it, - that none does, and NAME:TYPE a variable the expression may read. Now and then a number is read
from a tuple of 13 to 30 positions (LONG). About a third of the programs also make, read, change and
take apart values of types with fields, of which several types have each (FIELDS).
"""
import itertools
import random
import re

PRELUDE = """\
(import imports.flow)
(import imports.rnd_a)
(import imports.rnd_b)
(infix left 5 ~~)
(infix left 5 ^^)
(infix left 4 <+>)
(prefix 7 ~!)
(def (add k:num n:num) n + k)
(def (inc n:num) n + 1)
(def (mk n:num) (add n))
(def (tk g:num->num) (g 1))
(def (kk g) g)
(def (chk c:num m:text) (print "chk" c m))
(def (chk3 a:num c:num m:text) (print "chk3" a c m))
(def (tk_of g) g |> tk)
(def (add3 a:num b:num c:num) a + b + c)
(def (mk2 a:num) (add3 a))
(def (t2 f:num->num->num) (f 1 2) + (f 3 4))
(def (ap f x) (f x))
(def (tw f x) (f (f x)))
(def (sel c p q x) (if c p q x))
(def (each_of f l) (list.map f l))
(def @inline (il g:num->num x) (g x) + (g 2))
(def @inline (ia g x) (g x))
(def @inline (is g x) x |> g)
(def @inline (iv v) v)
(def @inline (iw v w) v |> w)
(def @inline (ip p) p)
(def @inline (iq p) p |> p)
(def @inline (ie v) (else v none))
(def @inline (ic c p q) (if c p q))
(def (~~ g:num->num n:num) (tk g) + n)
(def @inline (^^ g n) (if g 1 n 0))
(def @inline (<+> a b) (a, b) |> (x, y) = id |> x + y)
(def @inline @prefix (~! a) a |> inc)
(def (say g:num->num) (print "say" (g 1)))
(def (fn_of g:_->_) g)
(def (ln n:num) (print "ln" n) |> n)
(def @inline (pi x:num) (print "pi" x) |> x)
(def @inline (pj x) (print "pj") |> x)
(def @inline (up x:num) (x + 1))
(def @inline (tp x y) ((x, y)))
(def @inline (dm x y:num) y |> (add x))
(def (lmk n:num) (print "mk" n) |> (add n))
(def (nop x) (print "nop") |> x)
(def (pk c f g) (case (some v) f none g c))
(def (fp t:(num->num, num)) (f:num->num, n) = t |> (f n))
(type (bx a) <bx: num->num | nobx>)
(def (bv b) (case (bx f:num->num) (f 1) nobx 0 b))
(type (rp a) <rn: num->a | idl>)
(def (dp a:num) mk)
(def (gv g:num->(num->num) a b) h:num->num = (g a) |> (h b))
(def (ro o:(rp (num->num))) (case (rn g:num->(num->num)) (gv g 1 2) idl 0 o))
(def @inline (gi g:num->(num->num) a b) h:num->num = (g a) |> (h b))
(def (tk3 g) (print (g 4)))
(def @inline (isay x:num) (print "isay" x))
(def @inline (ichk c:num m:text) (print "ichk" c m))
(def @inline (ich3 a:num c m) (print "ich3" a c) |> (w = c |> (assert 1 m)))
(def (hp f x) (ap f x))
(def (hq f:num->num->num x) (ap f x))
(def (hr f a b) (ap f (a, b)) + (f a b))
(def (hs f a b) (f a b) + (ap f (a, b)))
(def (hu f a) (t2 f) |> (ap f a))
(def (hv f a b) (ap (f a) b))
(def @inline (hw f x) (ap f x))
(def @inline (hx f a b) (f a b) + (ap f (a, b)))
(def (sm t:(num, num)) (a, b) = t |> a + b)
(def (op t:(num?, num)) (a, b) = t |> (else 0 a) + b)
(def (og p:num->(num?, num)) (op (p 3)))
(def @inline (oi t:(num?, num)) (op t))
(def (oh t:(num->num?, num)) (f:num->num?, n) = t |> (else 0 (f n)))
xs = [1, 2]
ox = (opt.some 4)
fo = (opt.some inc)
el:[num] = (list.empty)
(def (opn l:[num?]) (list.filter_map id l))
(def (tr n:num p:(num, num)) (if (n < 1) p (tr (n - 1) ((a, b) = p |> (b, a + 1))) 0))
(def (tz p:(num, num)) (a, b) = p |> (a, b, a + b))
(def (ck c:num x:num) (print "ck" c) |> (assert c "zero") |> x)
(def (lp p:num->num n:num a:num) (if (n == 0) (p a) (lp p (n - 1) (p a)) 0))
(def (lw p:num->num l:[num] n:num) (if (n == 0) l (lw (add n) (list.concat l (list.map p l)) (n - 1)) 0))
(def (gb n:num) xs = (list.concat xs (list.one n)) |> (else n (list.index 1 xs)))
(def (gl p:num->num n:num) xs = (list.concat xs (list.one n)) |> (if (n == 0) (p (else 0 (list.index 2 xs))) (gl p (n - 1)) 0))
fl = (list.concat (list.one inc) (list.one (add 3)))
(type @derive eq @derive show ya <ya: (vx: num, vy: num)>)
(type @derive show (yb a) <yb: (vx: a, vn: num)>)
(type @derive show yv <yv: (vy: num, vx: num) | yw: (vx: num, vn: num, vy: num)>)
(type yf <yf: (vr: num->num, vn: num)>)
(type @derive show yj <yj: (vr: num, vx: [num])>)
(type yp <yp: (vn: num, vx: text) | yq>)
(def (dx a:ya) (.vx a) + 1)
(def (dr a) ((.vx a), (.vn a)))
(def (cx a) a |> (.vx = .vx + .vn))
(def @inline (ix a:yv) (.vx a) + (.vy a))
(def @inline (iy a) (.vr a) |> inc)
(def @inline (iz a) a |> (.vn = .vn + (.vx a)))
(def (ey a:ya) a)
(def (ev a:yv) a)
(def (rx a:ya) (case (ya (x, y)) (ya (y, x + 1)) a))
(def (rv a:yv) (case (yv (y, x)) (if (x > y) (yv (y, x)) (yw (x, y, 1)) 0) (yw (x, n, y)) (yw (x + n, n, y)) a))
(def (rb a) (case (yb (x, n)) (yb (x, n + 1)) a))
(def (rj a:yj) (case (yj (r, xs)) (yj (r + 1, (list.concat xs xs))) a))
(type @derive show (yl a) <yn | yc: (a, (yl a))>)
(def (yt n:num) (if (n == 0) yn (yc (n, (yt (n - 1)))) 0))
(def (ym k:num l:(yl num)) (case yn yn (yc (h, t)) (yc ((f64 (h + k)) * 0.5, (ym k t))) l))
(def (ys l:(yl num)) (case yn yn (yc (h, t)) (yc ((show h), (ys t))) l))
(def (yu l:(yl f64)) (case yn 0 (yc (h, t)) (num h) + (yu t) l))
(def (yk l:(yl text)) (case yn 0 (yc (_, t)) 1 + (yk t) l))
(type @derive show zt <zl | zn: (zt, num, text, zt)>)
(def (zs t:zt) (case zl 0 (zn (l, _, _, r)) (zs l) + 1 + (zs r) t))
(def (zi x:num t:zt) (case zl (zn (zl, x, "v", zl)) (zn (l, k, s, r)) (if ((x < k) && (s == "v")) (zn ((zi x l), k, s, r)) (zn (l, k, s, (zi x r))) 0) t))
(def (zb x:num t:zt) (case zl (zn (zl, x, "w", zl)) (zn (l, k, s, r)) (if ((zs l) <= (zs r)) (zn ((zb x l), k, s, r)) (zn (l, k, s, (zb x r))) 0) t))
""".splitlines()

NAME = re.compile(r"[A-Za-z_]\w*|~~|\^\^|<\+>|~!")


# The functions of one name in imports/rnd_a.tn and imports/rnd_b.tn, which the types choose among.
CHOSEN = ["sz", "tw2"]


def prelude_names(line):
    """The names the prelude line `line` defines or gives a precedence, or opens."""
    if line.startswith("(import imports.rnd_"):
        return CHOSEN
    if line.startswith("(type"):
        return re.findall(r"(\w+)(?=:| *>\))", line[line.index("<"):])
    if line.startswith("(def"):
        line = re.sub(r"^\(def (@\w+ )*\(", "", line)
    return NAME.findall(re.sub(r"^\((infix \w+|prefix) ", "", line))[:1]


PRELUDE_NAMES = [prelude_names(line) for line in PRELUDE]


def own(program):
    """`program` without the lines of the prelude."""
    return "\n".join(line for line in program.splitlines() if line.strip() and line not in PRELUDE)


def whole(source):
    """`source` after the lines of the prelude it needs."""
    needed, names = {0}, set(NAME.findall(source))
    defined = {n for line in source.splitlines() if line.startswith(("(def", "(type")) for n in prelude_names(line)}
    while True:
        more = {i for i, line in enumerate(PRELUDE_NAMES) if i not in needed and (names - defined) & set(line)}
        if not more:
            return "\n".join([PRELUDE[i] for i in sorted(needed)] + [source, ""])
        needed |= more
        for i in more:
            names.update(NAME.findall(PRELUDE[i]))


TYPES = {"num": "num", "fn": "num->num", "fn2": "num->num->num", "ffn": "num->(num->num)", "list": "[num]", "opt": "num?", "pair": "(num, num)",
         "ya": "ya", "yb": "(yb num)", "yv": "yv", "yf": "yf", "yj": "yj"}

LEAVES = {"num": ["1", "2", "7", "1", "2", "7", "0", "(-1)", "9223372036854775807", "(-9223372036854775808)"], "fn": ["(mk 2)", "(lmk 3)"], "fn2": ["(mk2 1)"], "ffn": ["(dp 1)"], "list": ["xs", "xs", "el"], "opt": ["ox", "ox", "(list.index 0 el)"], "pair": ["(1, 2)"],
          "ya": ["(ya (1, 2))", "(ya (.vy = 1, .vx = 7))"], "yb": ["(yb (3, 4))"], "yv": ["(yv (1, 2))", "(yw (1, 2, 3))"], "yf": ["(yf ((mk 2), 5))", "(yf (.vn = 1, .vr = inc))"], "yj": ["(yj (3, xs))"]}

ANY_TYPE = """
(kk <it>)
(nop <it>)
(iv <it>)
(<num> |> (print "p") |> <it^>)
(case (some v) <it^ v:num> none <it-> <opt>)
(case (some v:num) <it^ v:num> none <it-> <opt>)
(else <it> (opt.some <it>))
(pk ox <it> <it>)
(ap kk <it>)
(ap nop <it>)
(q = <num> |> <it q:num>)
(q:num = <num> |> <it q:num>)
(q:_ = <num> |> <it q:num>)
""".strip().splitlines()

BY_TYPE = {
    "num": """
(ap add <pair>)
(<apply> <f2> <pair>)
(<apply> <f2> <pair>)
(<pair> |> (<apply> <f2>))
(hr <f2> <num> <num>)
(hs <f2> <num> <num>)
(hx <f2> <num> <num>)
(h3:num->num->num = <f2> |> (<apply> h3 <pair>))
(<num> |> isay |> <num^>)
((<num>, "m") |> ichk |> <num>)
((<num>, "m") |> (ich3 <num>) |> <num>)
(<num> |> (isay <num>) |> <num^>)
(<pair> |> (ap (add3 <num>)))
((<num>, "m") |> chk |> <num^>)
((<num>, "m") |> (chk3 <num>) |> <num>)
((<num>, "m\\n\\t\\"\\\\") |> (chk3 <num>) |> <num>)
((distinct ["a\\tb", "a\\tb", "\\n"]) |> (filter (id > "\\n")) |> sz)
(add <num> <num>)
(inc <num>)
(pi <num>)
(up <num>)
(dm <num> <num>)
(<num> |> (dm <num^>))
(sm (tp <num> <num>))
(tk <f>)
(tk_of <f>)
(t2 <f2>)
(gv <ff> <num> <num>)
(gi <ff> <num> <num>)
(gv (if <num> <f2> <f2>) <num> <num>)
(ro (rn <ff>))
(ro (<ffn-> |> rn))
(ro (<fn2-> |> rn))
(ap <f> <num>)
(tw <f> <num>)
(sel <f> <f> <f> <num>)
(if <f> <f> <f> <num>)
(il <f> <num>)
(ia <f> <num>)
(is <f> <num>)
(iw <num> <num^>)
(<num> |> (ic <f> <f> <f>))
(<f> ~~ <num>)
(<num> ^^ <num>)
(<fn> ^^ <num>)
(<num> + <num>)
(<num> - <num>)
(<num> <+> <num>)
(<num> < <num>)
(<num> == <num>)
(<num> && <num>)
(<num> || <fn>)
(!<num>)
(~!<num>)
(else <num> <opt>)
(<num> |> <num^>)
(h:num->num = <f> |> (h <num>))
(h2:num->num->num = <f2> |> (h2 <num> 2))
(h:num->num = <f> |> r = (if (h:num->num = <f> |> (h <num>)) <f> <f> <num>) |> (add r (h 1)))
((<fn->, <num->) |> fp)
(fp (<f>, <num>))
(bv (bx <f>))
(sm <pair>)
(<pair> |> sm)
((a:num, b) = <pair> |> a + b)
(op (<num>, <num>))
(op (<opt>, <num>))
(og (<num^>, <num^>))
(oi (<num>, <num>))
(oh (<num^>, <num>))
(oh (<f>, <num>))
(e = <opt> |> e = <num> |> (else 0 e))
(u = (<opt>, <num>) |> u = (<num>, <num>) |> (op u))
((a2, b2) = (<opt>, <num>) |> (a2, b2) = (<num>, <num>) |> (else 0 a2) + b2)
((a3:num?, b3) = (<num>, <num>) |> (else b3 a3))
(sm (tr 2 <pair>))
(u4 = <pair> |> (sm (tr 2 u4)) + (sm u4))
((a4, b4, c4) = (tz <pair>) |> a4 + b4 * c4)
((a5, b5) = <pair> |> (if <num> (b5, a5) (a5 + 1, b5) 0) |> sm)
(<num> / <num>)
(<num> * <num>)
(<num> % <num>)
(-<num>)
(else <num> (div <num> <num>))
(<num> <= <num>)
(num ((u64 <num>) / (u64 <num>)))
(num ((u64 <num>) % (u64 <num>)))
(num ((u64 <num>) - (u64 <num>)))
((u64 <num>) < (u64 <num>))
(num ((i8 <num>) * (i8 <num>)))
(num ((i8 <num>) / (i8 <num>)))
(num ((i8 <num>) % -3i8))
(num (-(i8 <num>)))
(num (f64 <num>))
(else <num> (list.index <num> <list>))
(num ((f64 <num>) / (f64 <num>)))
((f64 <num>) / (f64 <num>) <= (f64 <num>))
(ck <num> <num>)
(lp <f> 3 <num>)
(gb <num>)
(gl <f> 2)
(c1:num = <num> |> (list.map (v1:num = id |> c1 = c1 + v1 |> <num^ v1:num>) <list>) |> c1)
(l1:[num] = <list> |> l2:[num] = l1 |> (list.map (v2:num = id |> l1 = (list.concat l2 l1) |> <num^ v2:num>) l2) |> l3 = (list.concat l1 l2) |> (else 7 (list.index <num-> (list.concat l3 l1))))
(distinct <list> |> (else <num-> (list.index 0)))
(sz <list>)
(sz <pair>)
(sz <num>)
(<list> |> sz)
(<pair> |> sz)
(tw2 <num> <num>)
(tw2 <f> <num>)
(<num> |> (tw2 <num>))
(<num> |> (tw2 <f>))
(ap sz <list>)
(<list> |> (sz + 1))
""",
    "fn": """
(hu <f2> <num>)
(h3:num->num->num = <f2> |> (<apply> h3 <num>))
(h4:num->num->num->num = add3 |> (<apply> (h4 <num>) <num>))
(ap <ff> <num>)
(h5:num->(num->num) = <ff> |> (h5 <num>))
(h6:num->num->num = <f2> |> (h6 <num>))
(ap add <num>)
(ap (add3 <num>) <num>)
(<num> |> (ap add))
(kk (ap add <num>))
(mk <num>)
(lmk <num>)
(kk (fn_of inc))
(else (fn_of inc) fo)
(fn_of <f>)
(case (some w:num->num) (fn_of w) none (mk 1) fo)
""",
    "fn2": """
(ap add3 <num>)
(mk2 <num>)
(kk (fn_of add))
""",
    "ffn": """
(dp <num>)
(kk (fn_of mk))
(case (rn w:num->(num->num)) (fn_of w) idl (dp 2) (rn <ff>))
""",
    "list": """
(list.map <f2> (list.one <pair>))
((list.one <pair>) |> (list.map <f2>))
(list.map <f> <list>)
(each_of <f> <list>)
(filter <f> <list>)
(list.one <num>)
[<num>]
[<num>, <num>, <num>]
[(<list> |> (list.index 0) |> (else <num>)), <num>]
(<num> |> [inc, (add <num>)])
([<num>] + <list>)
(opn [<num>, <opt>, none])
(list.concat <list> <list>)
(distinct <list>)
(lw <f> <list> 2)
(l4:[num] = <list> |> (list.map (v4:num = id |> l4 = (list.concat l4 (list.one v4)) |> <num^ v4:num l4:list>) l4) |> (list.concat l4 l4))
(<list> |> inc)
(<list> |> (add 2))
(<list> |> (list.map <f>))
""",
    "opt": """
(opt.some <num>)
(list.index 0 <list>)
""",
    "pair": """
(<num>, <num>)
(tr 3 <pair>)
((a7, b7) = <pair> |> (b7, a7 + <num>))
""",
}
BY_TYPE = {t: text.strip().splitlines() for t, text in BY_TYPE.items()}

# As BY_TYPE, of the types with fields.
FIELDS = {
    "num": """
(.vx <ya>)
(.vx <yv>)
(.vx <yb>)
(<ya> |> .vy)
(<yv> |> .vy)
(<yb> |> .vx)
(<yb> |> .vn)
(<yj> |> .vr)
(.vr <yj>)
(.vn <yf>)
(<yv> |> .vx |> <num^>)
(sm (<ya> |> (.vx, .vy)))
((<yb> |> (.vn, .vx)) |> sm)
(<ya> |> .vx + .vy)
(<yb> |> (.vx + .vn) |> inc)
(ix <yv>)
(dx <ya>)
(<ya> |> dx)
(s1 = <ya> |> (.vx s1) + (.vy s1))
(s1:yv = <yv> |> (.vx s1) * (.vy s1))
(s1 = <yb> |> s2 = (.vx s1) |> (<num s2:num> + s2))
(g7 = <yf> |> f1:num->num = (.vr g7) |> (f1 (.vn g7)))
(h7:num->num = (.vr <yf>) |> (h7 <num>))
(iy <yj>)
(<yj> |> iy)
(case (ya (v5 = .vy)) <num v5:num> <ya>)
(case (yv (v5 = .vx)) <num v5:num> (yw (v5 = .vn, v6 = .vx)) v5 + v6 <yv>)
(case (yb (v5, v6)) v5 + v6 <yb>)
(yu (ym <num-> (yt 3)))
(yk (ys (yt 2)))
(w5 = (yt 3) |> (yu (ym <num-> w5)) + (yk (ys w5)))
(zs (zi <num-> (zi <num-> (zb <num-> zl))))
(w6 = (zi <num-> (zi 3 zl)) |> (zs (zb <num-> w6)) + (zs w6))
(case (yf (g5:num->num = .vr)) (g5 <num>) <yf>)
(case (yp (v5 = .vn)) v5 yq <num-> (if <num> (yp (1, "a")) yq 1))
((list.one <ya>) |> .vx |> (list.index 0) |> (else 0))
(<list> |> (list.map (v7:num = id |> (ya (v7, 1)) |> .vy)) |> (else 0 (list.index 0)))
(else 0 (list.index 0 (.vx <yj>)))
""",
    "fn": """
(.vr <yf>)
(dr (yb (inc, 1)) |> (g6:num->num, _) = id |> (fn_of g6))
""",
    "list": """
(.vx <yj>)
(<yj> |> .vx)
((list.one <ya>) |> .vx)
(list.map .vr (list.one <yj>))
((list.one <yb>) |> (.vx = .vn) |> .vx)
(<list> |> (list.map (ya (id, 2))) |> .vx)
""",
    "pair": """
(dr <yb>)
(<ya> |> (.vy, .vx))
(case (ya (x8, y8)) (y8, x8) <ya>)
((.vn <yb>), (.vx <ya>))
""",
    "ya": """
(ya <pair>)
(<pair> |> ya)
(ya (<num>, <num>))
(ya (.vx = <num>, .vy = <num>))
(ya (.vy = <num>, .vx = <num>))
(<ya> |> (.vx = <num->))
(<ya> |> (.vy = .vx, .vx = .vy))
(<ya> |> (.vy = .vy + <num->))
(<ya> |> (.vx = (.vy |> <num^>)))
((.vx = <num->) <ya>)
((<ya> == <ya>) |> (ya (id, 1)))
(ey <ya>)
(s3 = <ya> |> s3 |> (.vx = (.vy s3)) |> ey)
((list.one <ya>) |> (.vx = .vy + 1) |> (list.index 0) |> (else <ya->))
(case (yb (v5 = .vn)) (ya (v5, v5)) <yb>)
(rx <ya>)
((a6, b6) = <pair> |> (ya (b6, a6)))
((a6, b6) = <pair> |> (if <num> (ya (b6, a6)) (ya (a6, <num>)) 0))
(case (ya (v5, v6)) (ya (v6, v5 + <num->)) <ya>)
(case (ya (v5, v6)) (if <num> (ya (v5, <num>)) (ya (v6, v6)) 0) <ya>)
""",
    "yb": """
(yb (<num>, <num>))
(yb (.vn = <num>, .vx = <num>))
(<yb> |> (.vx = .vn + .vx))
(<yb> |> (.vn = <num->, .vx = .vn))
(cx <yb>)
(<yb> |> cx)
(iz <yb>)
(<yb> |> iz)
(rb <yb>)
(case (yb (v5, v6)) (yb (v5, v6 + <num->)) <yb>)
""",
    "yv": """
(yv <pair>)
(yw (.vx = <num>, .vn = <num>, .vy = <num>))
(<yv> |> (.vx = .vy, .vy = .vx + <num->))
(<yv> |> (.vy = <num->))
(<yv> |> (.vy = .vx, .vx = .vy + 2))
(<yv> |> ev |> (.vx = .vx + 1))
(if <num> <yv> <yv> <num>)
(rv <yv>)
(case (yv (v5, v6)) (yv (v6, v5)) (yw (v5, v6, v7)) (yw (v5, v6 + <num->, v7)) <yv>)
""",
    "yf": """
(yf (<f>, <num>))
(yf (.vn = <num>, .vr = <fn->))
(<yf> |> (.vr = <fn->))
(<yf> |> (.vn = .vn + 1, .vr = inc))
(g8 = <yf> |> g8 |> (.vr = (.vr g8), .vn = <num->))
(g9 = <yf> |> h8:num->num = (.vr g9) |> g9 |> (.vn = (h8 <num->)))
""",
    "yj": """
(yj (<num>, <list>))
(yj (.vx = <list>, .vr = <num>))
(<yj> |> (.vx = (list.one 1), .vr = .vr * 2))
(<yj> |> (.vx = (.vx |> <list^>)))
(rj <yj>)
(case (yj (v5, v6)) (yj (v5 * 2, v6)) <yj>)
""",
}
FIELDS = {t: text.strip().splitlines() for t, text in FIELDS.items()}
# The bodies of functions of x, a number, and y, which has fields.
OF_FIELDS = """
(.vx y) + <num>
y |> .vn |> <num^>
y |> (.vx = x)
y |> (.vx = .vx + x)
y |> (.vn = <num->) |> .vn
((.vx y), (.vn y))
((.vy y), (.vx y)) |> sm
s4 = y |> (.vr s4) + x
(.vy y) + (.vx (ey y))
(ev y) |> .vy
((.vy y), (y == (ya (x, 2))))
((.vy y), (dx y))
y |> (.vy = .vx, .vx = x)
(if x (.vx y) <num> 1)
(list.one y) |> .vx
(list.one y) |> (.vn = x) |> .vn
h9:num->num = (.vr y) |> (h9 x)
y |> (.vr = .vr + x)
y |> (.vn = x, .vr = (mk 1))
(y |> (.vx = x)) |> cx |> .vx
(.vn (y |> (.vx = (.vn y))))
(y == (ya (x, 1)))
(iz (y |> (.vx = x))) |> .vn
(iy y) + x
(<num y:any>, (.vy y))
""".strip().splitlines()
FIELD_NAMES = ["vx", "vx", "vy", "vn", "vr"]

# A number read from a tuple of 13 to 30 positions: <long> the tuple, <names> what takes it apart,
# <sum> the sum of the positions named.
LONG = """
(<names> = <long> |> <sum>)
(w = <long> |> <names> = w |> <sum>)
(w = <long> |> <names> = (kk w) |> <sum>)
(w = <long> |> (print w) |> <names> = w |> <sum>)
(w = <long> |> w = (if <num> w <long> 0) |> <names> = w |> <sum>)
(w = <long> |> (w == <long>) + (w < <long>) + (w == (nop w)))
(w = (<long>, <num>) |> (w1, w2) = (ap kk w) |> <names> = w1 |> <sum> + w2)
(w = (list.one <long>) |> (case (some w1) (<names> = w1 |> <sum>) none <num-> (list.index 0 (distinct (list.concat w w)))))
(w = <long> |> c2:num = 0 |> (list.map (v:num = id |> <names> = w |> w = <long> |> c2 = c2 + <sum>) <list>) |> <names> = w |> c2 + <sum>)
(w = <long> |> (list.map (v:num = id |> <names> = w |> v + <sum>) <list>) |> (else 0 (list.index 1)))
""".strip().splitlines()

# What a position of a long tuple is, how its name is written and the number read from it.
POSITIONS = {
    "num": ("{}", "{}"),
    "pair": ("{}", "(sm {})"),
    "opt": ("{}", "(else 1 {})"),
    "list": ("{}", "(else 2 (list.index 0 {}))"),
    "fn": ("{}:num->num", "({} 3)"),
}

FOR_PARAMETER = {
    "f": ["inc", "id", "(add <num^>)", "<num^>", "<fn->", "<fn->", "(<num^> |> inc)", "(<num^> |> (add 2))"],
    "apply": ["hp", "hq", "hw", "ap"],
    "ff": ["mk", "add", "lmk", "(mk <num^>)", "(mk inc)", "(add3 <num->)", "<ffn->", "<fn2->"],
    "f2": ["add", "(add3 <num->)", "<fn2->"],
}

FUNCTIONS = {
    1: "inc mk tk kk tk_of mk2 t2 dp ro rn iv ip iq ie list.one opt.some show fn_of ln nop sm pi pj up print distinct isay op og oi oh",
    2: "add ap tw each_of il ia is iw else list.map filter list.index tp dm assert union ichk hp hq hu hw",
    3: "add3 ic hr hs hv hx gv gi",
    4: "sel if",
}
FUNCTIONS = [(f, n) for n, names in FUNCTIONS.items() for f in names.split()]
OPERATORS = "+ - * ~~ ^^ <+> && || == != < >=".split()
FIELD_ATOMS = LEAVES["ya"] + LEAVES["yb"] + LEAVES["yv"] + LEAVES["yf"] + LEAVES["yj"] + [".vx", ".vn", "yq"]
ATOMS = '1 2 5 0 xs ox id "a" "a\\nb\\t" fo none empty inc add mk kk add3 (inc) (id)'.split()

PLACE = re.compile(r"<(any|it|apply|f2|ff|f|num|fn2|ffn|fn|list|opt|pair|y[abvfj])([\^-]?)((?: \w+:\w+)*)>")


class Maker:
    def __init__(self, seed):
        self.random = random.Random(seed)
        self.group = []
        self.fields = False
        self.bound = 0

    def one(self, options):
        return self.random.choice(options)

    def chance(self, p):
        return self.random.random() < p

    def fill(self, template, depth, names, fed=False, it=None):
        """`template` with its places filled, each to `depth`: `names` the variables in scope with
        their types, `fed` whether a value comes before, `it` the type of <it>."""

        def place(m):
            kind, mark, more = m.groups()
            scope = names + [tuple(v.split(":")) for v in more.split()]
            after = {"^": True, "-": False, "": fed}[mark]
            if kind == "any":
                return self.untyped(depth, [n for n, _ in scope])
            if kind in FOR_PARAMETER:
                return self.fill(self.one(FOR_PARAMETER[kind]), depth - 1, scope, after)
            return self.typed(it if kind == "it" else kind, depth, scope, after)

        return PLACE.sub(place, template)

    def typed(self, t, depth, names, fed):
        own = [n for n, u in names if u == t]
        if fed and t in ("fn", "fn2", "ffn"):
            own = [f"(fn_of {n})" for n in own]
        if depth <= 0 or self.chance(0.15):
            return self.one(LEAVES[t] + (["id", "inc"] if fed and t == "num" else []) + own * 3)
        if t == "num" and self.chance(0.01):
            return self.long(depth, names, fed)
        if self.chance(0.1):
            return self.nested(t, depth, names, fed)
        if self.fields and t in FIELDS and self.chance(0.5 if t in BY_TYPE else 0.85):
            options = FIELDS[t]
        else:
            options = BY_TYPE[t] if t in BY_TYPE and self.chance(0.75) else ANY_TYPE + [f"(q:{TYPES[t]} = <it> |> <it q:{t}>)"]
        return self.fill(self.one(options), depth - 1, names, fed, t)

    def long(self, depth, names, fed):
        """A number read from a tuple of 13 to 30 positions (LONG)."""
        template = self.one(LONG)
        kinds = ["num"] * 6 + ["pair", "opt", "list"] + ([] if any(s in template for s in ("==", "print", "distinct")) else ["fn"])
        kinds = [self.one(kinds) for _ in range(self.random.randint(13, 30))]
        read = sorted(self.random.sample(range(len(kinds)), self.random.randint(1, 4)))
        named = [POSITIONS[t][0].format(f"p{k}") if k in read else "_" for k, t in enumerate(kinds)]
        total = " + ".join(POSITIONS[kinds[k]][1].format(f"p{k}") for k in read)

        def made(_):
            return "(" + ", ".join(f"<{t}>" if self.chance(0.1) else self.one(LEAVES[t]) for t in kinds) + ")"

        template = template.replace("<names>", f"({', '.join(named)})").replace("<sum>", total)
        return self.fill(re.sub("<long>", made, template), depth - 1, names, fed)

    def apart(self, depth):
        """The type of a value to take apart: a kind of TYPES, or one made of others."""
        if depth <= 0 or self.chance(0.2):
            return self.one(["num", "num", "num", "fn", "list"])
        r = self.random.random()
        if r < 0.4:
            return ("opt", self.apart(depth - 1))
        if r < 0.8:
            return ("pair", *(self.apart(depth - 1) for _ in range(self.one([2, 2, 3]))))
        return self.one(["ya", "yv", "yl", "yl"])

    def value_of(self, t, depth):
        """A template of a value of the type `t`."""
        if isinstance(t, str):
            if t == "yl":
                return f"(yc (<num>, {self.value_of(t, depth - 1)}))" if depth > 0 and self.chance(0.75) else self.one(["yn", "(yt 2)"])
            return f"<{t}>"
        if t[0] == "opt":
            return "none" if self.chance(0.3) else f"(opt.some {self.value_of(t[1], depth)})"
        return "(" + ", ".join(self.value_of(u, depth) for u in t[1:]) + ")"

    def name_of(self, t):
        """A pattern that takes every value of the type `t`, with the names it binds and their types."""
        if self.chance(0.3):
            return "_", []
        self.bound += 1
        n = f"r{self.bound}"
        kind = {("opt", "num"): "opt", ("pair", "num", "num"): "pair"}.get(t, t)
        return (f"{n}:num->num" if t == "fn" else n), [(n, kind)] if kind in TYPES else []

    def names_of(self, t):
        """`name_of`, a tuple taken apart."""
        if not isinstance(t, tuple) or t[0] != "pair" or self.chance(0.2):
            return self.name_of(t)
        parts = [self.names_of(u) for u in t[1:]]
        return f"({', '.join(p for p, _ in parts)})", [n for _, ns in parts for n in ns]

    def patterns(self, t, depth):
        """Patterns each value of the type `t` has exactly one of, with the names each binds."""
        tag = {"ya": [("ya", ("pair", "num", "num"))], "yv": [("yv", ("pair", "num", "num")), ("yw", ("pair", "num", "num", "num"))], "yl": [("yn", None), ("yc", ("pair", "num", "yl"))]}
        if t[0] == "opt":
            tags = [("some", t[1]), ("none", None)]
        elif isinstance(t, str):
            tags = tag.get(t)
        else:
            tags = None
        if depth <= 0 or tags is None and t[0] != "pair" or self.chance(0.1):
            return [self.names_of(t)]
        if tags is None:
            rows = [([], [])]
            for u in t[1:]:
                under = self.patterns(u, depth - 1) if len(rows) < 4 else [self.names_of(u)]
                rows = [(ps + [p], ns + more) for ps, ns in rows for p, more in under]
            return [(f"({', '.join(ps)})", ns) for ps, ns in rows]
        rows = []
        for n, c in tags:
            rows += [(n, [])] if c is None else [(f"({n} {p})", ns) for p, ns in self.patterns(c, depth - 1)]
        self.random.shuffle(rows)
        return rows

    def nested(self, t, depth, names, fed):
        """A case whose patterns go into what a tag carries, or names of a tuple in a tuple."""
        if self.chance(0.2):
            of = ("pair", ("pair", "num", self.apart(1)), self.apart(1))
            (ps, ns), value = self.names_of(of), self.value_of(of, 1)
            if ps.startswith("("):
                more = "".join(f" {n}:{k}" for n, k in ns)
                return self.fill(f"({ps} = {value} |> <{t}-{more}>)", depth - 1, names, fed)
        if self.chance(0.35):
            return self.overlapping(t, depth, names, fed)
        of = self.apart(3)
        if isinstance(of, str):
            of = ("opt", of)
        rows = self.patterns(of, self.one([2, 3, 4]))
        while re.match(r"\w", rows[0][0]) and rows[0][1] or rows[0][0] == "_":
            rows = self.patterns(of, self.one([2, 3, 4]))
        if len(rows) > 1 and self.chance(0.5):
            rows = rows[: self.random.randint(1, len(rows) - 1)] + [("_", [])]
        body = lambda ns: f"<{t}-{''.join(f' {n}:{k}' for n, k in ns)}>"
        branches = " ".join(f"{p} {self.one([body(ns), body(ns), self.one(LEAVES[t])])}" for p, ns in rows)
        value = self.value_of(of, 3)
        template = f"({value} |> (case {branches}))" if self.chance(0.2) else f"(case {branches} {value})"
        return self.fill(template, depth - 1, names, fed)

    def overlapping(self, t, depth, names, fed):
        """A case on a tuple whose branches take some values together, so that several ways lead to one."""
        kinds = [self.apart(2) for _ in range(self.random.randint(2, 6))]
        parts, count = [], 1
        for k in kinds:
            parts.append(self.patterns(k, 2) if count < 300 else [self.names_of(k)])
            count *= len(parts[-1])
        left = set(itertools.product(*(range(len(ps)) for ps in parts)))
        rows = []
        for _ in range(self.random.randint(3, 9)):
            row = [None if self.chance(0.5) else self.random.randrange(len(ps)) for ps in parts]
            taken = {v for v in left if all(r is None or r == x for r, x in zip(row, v))}
            if taken:
                left -= taken
                rows.append([self.name_of(k) if r is None else ps[r] for r, ps, k in zip(row, parts, kinds)])
        rows = [(f"({', '.join(p for p, _ in row)})", [n for _, ns in row for n in ns]) for row in rows]
        if left:
            rows.append(("_", []))
        body = lambda ns: f"<{t}-{''.join(f' {n}:{k}' for n, k in ns)}>"
        branches = " ".join(f"{p} {self.one([body(ns), body(ns), self.one(LEAVES[t])])}" for p, ns in rows)
        value = self.value_of(("pair", *kinds), 2)
        form = self.one(["(case {b} {v})", "({v} |> (case {b}))", "(t{n} = {v} |> (case {b} t{n}))"])
        self.bound += 1
        return self.fill(form.format(b=branches, v=value, n=self.bound), depth - 1, names, fed)

    def untyped(self, depth, names):
        r = self.random.random()
        if depth <= 0 or self.chance(0.18):
            return self.one(ATOMS + names * 5 + (FIELD_ATOMS if self.fields else []))
        if self.fields and self.chance(0.3):
            template = self.field_template(names)
        elif r < 0.55:
            f, n = self.one(self.group if self.group and self.chance(0.3) else FUNCTIONS)
            given = n if self.chance(0.6) else self.random.randint(0, n)
            template = f"({' '.join([f] + ['<any>'] * given)})" if given else self.one([f, f"({f})"])
        elif r < 0.68:
            template = "(<any> |> <any>)"
        elif r < 0.82:
            template = f"(<any> {self.one(OPERATORS)} <any>)"
        elif r < 0.84:
            template = self.one(["(!<any>)", "(~!<any>)"])
        elif r < 0.89:
            template = f"({self.one(names or ['inc'])} <any>)"
        elif r < 0.92:
            template = "(<any>, <any>)"
        elif r < 0.96:
            name = self.one(["q", "q:num", "q:num->num", "q:_->_", "q:_", "q:num->num->num", "q:num->(num->num)"])
            template = f"({name} = <any> |> <any q:any>)"
        else:
            name = self.one(["v", "v:num", "v:num->num", "_", "v:_->_", "v:_"])
            branch = "<any>" if name == "_" else "<any v:any>"
            template = f"(case (some {name}) {branch} none <any>{self.one([' <any>', ' <any>', ''])})"
        return self.fill(template, depth - 1, [(n, "any") for n in names])

    def field_template(self, names):
        """An expression that reads or changes fields, whatever the types."""
        f, g = self.one(FIELD_NAMES), self.one(FIELD_NAMES)
        x = self.one(names) if names and self.chance(0.5) else "<any>"
        changes = [f".{f} = <any>", f".{f} = <any>", f".{f} = .{g}", f".{f} = .{f} + 1", f".{f} = <any>, .{g} = <any>", f".{f} = .{g}, .{g} = .{f}"]
        change = f"({self.one(changes)})"
        return self.one([f"(.{f} {x})", f"(.{f} {x})", f"({x} |> .{f})", f"({x} |> (.{f}, .{g}))", f"({x} |> {change})", f"({x} |> {change})", change, f"(list.map .{f} {x})", f"({x} |> .{f} + .{g})"])

    def twins(self, head, body, call):
        """The program with its function a def and an @inline def."""
        return [f"(def {inline}(z {head}) {body})\n{call}" for inline in ("", "@inline ")]

    def calling_each_other(self):
        """Two defs that may call each other, in a place that is never run: they need not end."""
        params = [self.one([["x"], ["x", "y"], ["x", "g", "n"]]) for _ in "zw"]
        self.group = list(zip("zw", map(len, params)))
        heads = [" ".join([f] + [n + self.one(["", "", ":_", ":_", ":num", ":_->_"]) for n in ns]) for f, ns in zip("zw", params)]
        defs = [f"(def ({h}) {self.untyped(2, ns)})" for h, ns in zip(heads, params)]
        call = self.fill(f"(case (some v:num) (({' '.join(['z'] + ['<any>'] * len(params[0]))}) |> 0) none 1 (list.index 9 xs))", 1, [])
        self.group = []
        return ["\n".join(defs + [call])]

    def any_program(self):
        if self.chance(0.1):
            return self.calling_each_other()
        if self.chance(0.1):
            name = self.one(["q", "q", "q:_", "q:[num]", "q:num?"])
            return [self.fill(f"{name} = <any>\n<any q:any>\n(print <any q:any>)", 2, [])]
        r = self.random.random()
        if r < 0.2:
            return [self.fill("<any>", 3, [])]
        if r < 0.3:
            return [self.fill("<any>\n<any>", 2, [])]
        if r < 0.4:
            return [self.fill("(print <any>)", 3, [])]
        if r < 0.48:
            name = self.one(["f:num->num", "f:_->_", "f:num->num->num", "f:num->(num->num)", "f:num", "f"])
            return [self.fill(f"{name} = <any>\n(print (f 1))", 3, [])]
        names = self.one([["x"], ["x", "y"], ["x", "g"], ["x", "y", "z"]])
        typed = self.chance(0.45)
        head = " ".join(n + (self.one(["", ":_", ":_", ":num", ":num->num", ":_->_", ":[num]", *([":ya", ":yv", ":(yb _)"] if self.fields else [])]) if typed else "") for n in names)
        body = ("", f"{self.one(names)} |> ")[self.chance(0.4)] + self.untyped(3, names)
        given = len(names) if self.chance(0.7) else self.random.randint(0, len(names))
        call = f"({' '.join(['z'] + ['<any>'] * given)})" if given else "z"
        if self.chance(0.35):
            call = f"<any> |> {call}"
        if self.chance(0.15):
            call = f"({call}) + 1"
        if self.chance(0.5):
            call = f"(print ({call}))"
        return self.twins(head, body, self.fill(call, 1, []))

    def typed_program(self):
        r = self.random.random()
        if r < 0.35:
            return [self.fill(f"(print <{self.one(['num', 'num', 'list', 'pair', 'opt'])}>)", self.one([2, 3, 4]), [])]
        if r < 0.45:
            return [self.fill("(say <f>)\n(tk3 <f>)", 4, [])]
        if r < 0.55:
            return [self.fill("<num>\n", 2, []) + self.fill(f"(print <{self.one(['num', 'list'])}^>)", 3, [])]
        second = self.one(["num", "fn"] + (["ya", "yb", "yv", "yf", "yj"] if self.fields else []))
        names = [("x", "num"), ("y", second)]
        if second in FIELDS and second not in BY_TYPE and self.chance(0.6):
            body = self.fill(self.one(OF_FIELDS), 2, names)
        elif self.chance(0.35):
            last = self.one(["(<num>, <num>)", "(<num>, <num>)", "(opt.some <num>)", "(list.one <num>)", "<pair>"])
            steps = ["<num->", *self.one([[], [], ["<num^>"]]), last.replace("num>", "num^>").replace("pair>", "pair^>")]
            body = self.fill(" |> ".join(steps), self.one([1, 2]), names)
            body = f"({body})" if self.chance(0.3) else body
        elif self.chance(0.3):
            body = self.fill(f"{self.one(['x', 'y' if second == 'num' else 'x'])} |> <num^>", 2, names)
        else:
            body = self.fill(f"<{self.one(['num', 'num', 'num', 'pair', 'list', 'opt'])}>", self.one([2, 3]), names)
        calls = {"num": ["(print (z <num> <num>))", "(<num> |> (print (z <num^>)))"], "fn": ["(print (z <num> <f>))"]}
        calls = calls.get(second, [f"(print (z <num> <{second}>))", f"(<{second}> |> (z <num->) |> print)"])
        head = self.one(["x y", f"x:num y:{TYPES[second]}", "x:_ y:_"])
        return self.twins(head, body, self.fill(self.one(calls), 1, []))


def programs(seed, count):
    """`count` programs or a few more, in lists: one, or the twins of a def and an @inline def."""
    maker, made, out = Maker(seed), 0, []
    while made < count:
        maker.fields = maker.chance(0.35)
        group = maker.typed_program() if maker.chance(0.55) else maker.any_program()
        out.append([whole(p) for p in group])
        made += len(group)
    return out
