//! A term kept for later: its nodes in one list of words, which name the types by their places in a
//! list beside it. So do the terms it is made of: `Ty::Var(k)` in them is the type `k`.

use super::*;
use crate::interp::eval::{on_new_stack, stack_low};

/// Each node is its kind with a number, then its type and what it is written from, then what is
/// of its kind, then its parts.
pub(crate) struct Packed {
    words: Box<[u32]>,
    callees: Box<[Kept]>,
    lits: Box<[Lit]>,
}

/// A callee as a draft keeps it: no `Callee::Inline`, whose terms would make the type of every
/// definition hold the core's, deep enough for rustc's `Send` proof of the statics to overflow.
#[derive(Clone)]
enum Kept {
    Def(Arc<Def>),
    Builtin(BuiltinRef),
    Same(BuiltinRef),
    Join(Arc<RoleCall>, Joins),
    Convert(Arc<RoleCall>),
}

/// The functions called keep terms of their own.
impl Drop for Packed {
    fn drop(&mut self) {
        crate::interp::eval::drop_deep(&mut self.callees, Default::default);
    }
}

const VAR: u32 = 0;
const GLOBAL: u32 = 1;
const LIT: u32 = 2;
const CALL: u32 = 3;
const APPLY: u32 = 4;
const FN: u32 = 5;
const TUPLE: u32 = 6;
const CASE: u32 = 7;
const BLOCK: u32 = 8;
/// A `BLOCK` with a value.
const VALUE: u32 = 9;
const SCOPE: u32 = 10;

const LET: u32 = 0;
const SET: u32 = 1;
const UNPACK: u32 = 2;
const DO: u32 = 3;

/// The kinds of a node are told by so many bits.
const BITS: u32 = 4;

/// `None` as 0.
fn some(v: Option<u32>) -> u32 {
    v.map_or(0, |v| v + 1)
}

fn opt(w: u32) -> Option<u32> {
    w.checked_sub(1)
}

#[derive(Default)]
struct Pack {
    words: Vec<u32>,
    callees: Vec<Kept>,
    lits: Vec<Lit>,
}

impl Packed {
    pub(crate) fn of(t: &Term) -> Packed {
        let mut p = Pack { words: Vec::with_capacity(512), ..Pack::default() };
        p.term(t);
        Packed { words: p.words.into(), callees: p.callees.into(), lits: p.lits.into() }
    }

    /// The term, whose types are `types`.
    pub(crate) fn term(&self, types: &[Ty]) -> Term {
        Unpack { of: self, types, words: self.words.iter() }.term()
    }
}

impl Pack {
    fn head(&mut self, kind: u32, n: usize) {
        self.words.push(u32::try_from(n << BITS).expect("a number of a term") | kind);
    }

    fn ty(&mut self, t: &Ty) {
        self.words.push(match t {
            Ty::Var(k) => k + 1,
            Ty::Nothing => 0,
            _ => unreachable!("a type by its place"),
        });
    }

    fn terms(&mut self, ts: &[Term]) {
        ts.iter().for_each(|t| self.term(t));
    }

    fn term(&mut self, t: &Term) {
        if stack_low() {
            return on_new_stack(|| self.term(t));
        }
        let (kind, n) = match &t.kind {
            Kind::Var(v) => (VAR, *v as usize),
            Kind::Global(i) => (GLOBAL, *i),
            Kind::Lit(l) => {
                self.lits.push((**l).clone());
                (LIT, self.lits.len() - 1)
            }
            Kind::Call(c) => (CALL, c.args.len()),
            Kind::Apply(_, args) => (APPLY, args.len()),
            Kind::Fn(f) => (FN, f.params.len()),
            Kind::Tuple(ts) => (TUPLE, ts.len()),
            Kind::Case(c) => (CASE, c.arms.len()),
            Kind::Block(ss, None) => (BLOCK, ss.len()),
            Kind::Block(ss, Some(_)) => (VALUE, ss.len()),
            Kind::Scope(_) => (SCOPE, 0),
            Kind::Later(_) => unreachable!("a term not decided"),
        };
        self.head(kind, n);
        self.ty(&t.ty);
        self.words.push(some(t.from));
        match &t.kind {
            Kind::Var(_) | Kind::Global(_) | Kind::Lit(_) | Kind::Later(_) => {}
            Kind::Call(c) => {
                self.callees.push(match &c.callee {
                    Callee::Def(d) => Kept::Def(d.clone()),
                    Callee::Builtin(b) => Kept::Builtin(b.clone()),
                    Callee::Same(b) => Kept::Same(b.clone()),
                    Callee::Join(r, j) => Kept::Join(r.clone(), *j),
                    Callee::Convert(r) => Kept::Convert(r.clone()),
                    Callee::Inline(_) => unreachable!("an @inline call in a draft"),
                });
                self.words.extend([self.callees.len() as u32 - 1, c.types.len() as u32, c.dicts.len() as u32]);
                c.types.iter().for_each(|t| self.ty(t));
                self.words.extend(c.dicts.iter().map(|d| if let DictSrc::Slot(k) = d { *k } else { unreachable!("a need of the draft") }));
                self.terms(&c.args);
            }
            Kind::Apply(f, args) => {
                self.term(f);
                self.terms(args);
            }
            Kind::Fn(f) => {
                let node = f.node.unwrap_or_default();
                let flags = u32::from(f.holds == Holds::Copies) | u32::from(f.node.is_some()) << 1;
                self.words.extend([flags, node as u32, (node >> 32) as u32, some(f.of)]);
                self.words.extend(&f.params);
                self.term(&f.body);
            }
            Kind::Tuple(ts) => self.terms(ts),
            Kind::Case(c) => {
                self.words.push(u32::from(c.known));
                self.term(&c.of);
                for a in &c.arms {
                    self.shape(&a.shape);
                    self.words.push(some(a.bind));
                    self.term(&a.body);
                }
            }
            Kind::Block(ss, t) => {
                ss.iter().for_each(|s| self.stmt(s));
                t.iter().for_each(|t| self.term(t));
            }
            Kind::Scope(t) => self.term(t),
        }
    }

    fn shape(&mut self, s: &Shape) {
        crate::interp::eval::deep(|| match s {
            Shape::Any => self.words.push(0),
            Shape::Name => self.words.push(1),
            Shape::Tag(t, c) => {
                self.words.extend([2, t.0]);
                self.shape(c);
            }
            Shape::Tuple(ps) => {
                self.words.extend([3, ps.len() as u32]);
                ps.iter().for_each(|p| self.shape(p));
            }
        })
    }

    fn stmt(&mut self, s: &Stmt) {
        let t = match s {
            Stmt::Let(v, t) => {
                self.head(LET, *v as usize);
                t
            }
            Stmt::Global(i, t) => {
                self.head(SET, *i);
                t
            }
            Stmt::Unpack(vs, t) => {
                self.head(UNPACK, vs.len());
                self.words.extend(vs.iter().map(|v| some(*v)));
                t
            }
            Stmt::Do(t) => {
                self.head(DO, 0);
                t
            }
        };
        self.term(t);
    }
}

struct Unpack<'p> {
    of: &'p Packed,
    types: &'p [Ty],
    words: std::slice::Iter<'p, u32>,
}

impl Unpack<'_> {
    fn word(&mut self) -> u32 {
        *self.words.next().expect("a whole term")
    }

    fn list<R>(&mut self, n: u32, mut f: impl FnMut(&mut Self) -> R) -> Vec<R> {
        (0..n).map(|_| f(self)).collect()
    }

    fn ty(&mut self) -> Ty {
        opt(self.word()).map_or(Ty::Nothing, |k| self.types[k as usize].clone())
    }

    fn term(&mut self) -> Term {
        if stack_low() {
            return on_new_stack(|| self.term());
        }
        let head = self.word();
        let n = head >> BITS;
        let (ty, from) = (self.ty(), opt(self.word()));
        let kind = match head & ((1 << BITS) - 1) {
            VAR => Kind::Var(n),
            GLOBAL => Kind::Global(n as usize),
            LIT => Kind::Lit(Box::new(self.of.lits[n as usize].clone())),
            CALL => {
                let callee = match self.of.callees[self.word() as usize].clone() {
                    Kept::Def(d) => Callee::Def(d),
                    Kept::Builtin(b) => Callee::Builtin(b),
                    Kept::Same(b) => Callee::Same(b),
                    Kept::Join(r, j) => Callee::Join(r, j),
                    Kept::Convert(r) => Callee::Convert(r),
                };
                let (types, dicts) = (self.word(), self.word());
                let types = self.list(types, Self::ty);
                let dicts = if dicts == 0 { Arc::default() } else { self.list(dicts, |u| DictSrc::Slot(u.word())).into() };
                Kind::Call(Box::new(Call { callee, types, dicts, args: self.list(n, Self::term) }))
            }
            APPLY => Kind::Apply(Box::new(self.term()), self.list(n, Self::term)),
            FN => {
                let flags = self.word();
                let node = u64::from(self.word()) | u64::from(self.word()) << 32;
                let of = opt(self.word());
                Kind::Fn(Box::new(Fn {
                    holds: if flags & 1 == 1 { Holds::Copies } else { Holds::Shares },
                    uses: Uses::default(),
                    params: self.list(n, Self::word),
                    body: self.term(),
                    node: (flags & 2 == 2).then_some(node),
                    of,
                }))
            }
            TUPLE => Kind::Tuple(self.list(n, Self::term)),
            CASE => Kind::Case(Box::new(Case {
                known: self.word() == 1,
                of: self.term(),
                arms: self.list(n, |u| Arm { shape: u.shape(), bind: opt(u.word()), body: u.term() }),
            })),
            BLOCK => Kind::Block(self.list(n, Self::stmt), None),
            VALUE => Kind::Block(self.list(n, Self::stmt), Some(Box::new(self.term()))),
            _ => Kind::Scope(Box::new(self.term())),
        };
        Term { kind, ty, from }
    }

    fn shape(&mut self) -> Shape {
        crate::interp::eval::deep(|| match self.word() {
            0 => Shape::Any,
            1 => Shape::Name,
            2 => Shape::Tag(Sym(self.word()), Arc::new(self.shape())),
            _ => {
                let n = self.word();
                Shape::Tuple(self.list(n, Self::shape).into())
            }
        })
    }

    fn stmt(&mut self) -> Stmt {
        let head = self.word();
        let n = head >> BITS;
        match head & ((1 << BITS) - 1) {
            LET => Stmt::Let(n, self.term()),
            SET => Stmt::Global(n as usize, self.term()),
            UNPACK => Stmt::Unpack(self.list(n, |u| opt(u.word())), self.term()),
            _ => Stmt::Do(self.term()),
        }
    }
}
