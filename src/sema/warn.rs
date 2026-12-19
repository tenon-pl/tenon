//! Warnings about parts of the pipelines that do nothing.

use super::check::Dropped;
use super::ast::{Pipe, Slot};
use super::program::Compiled;
use crate::sym::{Name, Sym};
use crate::interp::vars::{parsing, var, var_names};

impl Compiled {
    /// Parts of the pipelines that do nothing, given what each function's body uses (`uses`): a
    /// value variable never read in its pipeline or bound again before any read on every path, a
    /// global variable assigned at the end of its sequence, and one assigned again in its
    /// sequence before any read of it or any other step.
    pub(crate) fn warnings_of(&self, all: &[(String, super::check::Uses)]) -> Vec<String> {
        parsing(&mut self.globals.clone(), || self.warnings_here(all))
    }

    /// The warnings of the steps and functions a session read last (`Compiled::check_new`):
    /// `tops` by sequence, `defs` by name; no variable is reported as never read.
    pub(crate) fn warnings_new(&self, from: usize, tops: &[(String, super::check::Uses)], defs: &[(String, super::check::Uses)]) -> Vec<String> {
        let mut out = Vec::new();
        parsing(&mut self.globals.clone(), || {
            let globals = var_names();
            let mut drops = self.top_drops(from);
            drops[0].clear();
            seq_warnings(tops, &drops, &mut out);
            out.extend(locals(&tops[0].1, &[], false, &std::cell::OnceCell::new(), &globals, &|w| w).concat());
            self.def_warnings(defs, &globals, &mut out);
        });
        out
    }

    /// The top-level steps from `from` on that drop the value before them, by sequence.
    fn top_drops(&self, from: usize) -> Vec<Vec<Dropped>> {
        let seqs: crate::hash::FastMap<usize, usize> = self.program[from..].iter().map(|t| (std::sync::Arc::as_ptr(&t.pipe) as usize, t.seq)).collect();
        let mut out: Vec<Vec<Dropped>> = vec![Vec::new(); self.seqs.len() + 1];
        for d in self.drafts.all() {
            if let Some(seq) = d.items.first().and_then(|i| seqs.get(&i.at)) {
                out[*seq].extend_from_slice(&d.drops);
            }
        }
        out
    }

    fn def_warnings(&self, defs: &[(String, super::check::Uses)], globals: &[&str], out: &mut Vec<String>) {
        let mut last: crate::hash::FastMap<Sym, Option<&super::defs::Def>> = defs.iter().filter_map(|(n, _)| Sym::find(n)).map(|n| (n, None)).collect();
        for d in self.defs.iter().rev() {
            if let Some(e @ None) = last.get_mut(&d.name) {
                *e = Some(d);
            }
        }
        let prefixes = std::cell::OnceCell::new();
        for (name, uses) in defs {
            let at = |w: String| format!("{name}: {w}");
            let params = Sym::find(name).and_then(|n| last[&n]).map_or_else(Vec::new, |d| d.bound());
            let [unread, again, named] = locals(uses, &params, true, &prefixes, globals, &at);
            out.extend(unread);
            out.extend(uses.idle_cases.iter().map(|c| at(format!("the branch _ of case takes no value: {c}"))));
            out.extend(again);
            let drops = uses.draft.as_ref().and_then(|w| w.1.get()).map_or(&[][..], |d| &d.drops);
            out.extend(Dropped::shown(drops, uses).iter().map(|v| at(format!("{v} does not read the previous step's output, which is dropped"))));
            out.extend(named);
        }
    }

    fn warnings_here(&self, all: &[(String, super::check::Uses)]) -> Vec<String> {
        let mut out = Vec::new();
        let globals = var_names();
        let tops = self.seqs.len() + 1;
        seq_warnings(&all[..tops], &self.top_drops(0), &mut out);
        out.extend(locals(&all[0].1, &[], true, &std::cell::OnceCell::new(), &globals, &|w| w).concat());
        self.def_warnings(&all[tops..], &globals, &mut out);
        let unread = self.unread_globals();
        let skip: rustc_hash::FxHashSet<&str> = unread.iter().map(String::as_str).collect();
        let read = Prefixes::of(globals.iter().copied().filter(|g| !skip.contains(g)));
        out.extend(unread.iter().map(|n| unknown(format!("{n} is defined and never read"), n, read.nearest(n))));
        out
    }

    /// The variables of the program's own module that no pipeline or top-level step reads, as
    /// the program writes them.
    pub(crate) fn unread_globals(&self) -> Vec<String> {
        let own = &self.globals.space.own;
        let defined: Vec<usize> = self.globals.vars.as_slice()[self.default_globals..].iter().copied().filter(|i| var(*i).module == *own).collect();
        if defined.is_empty() {
            return Vec::new();
        }
        let mut read: rustc_hash::FxHashSet<usize> = Default::default();
        let mut reads = |p: &Pipe| {
            super::defs::any(p, &mut |q| {
                if let Pipe::Var(Slot::Global(i), _) | Pipe::Bind(Slot::Global(i), ..) = q {
                    read.insert(*i);
                }
                false
            })
        };
        for t in self.program.iter().skip(self.defaults).filter(|t| t.seq == 0) {
            reads(if let Pipe::Bind(Slot::Global(_), v, ..) = &*t.pipe { v } else { &t.pipe });
        }
        let redefined = self.redefined.iter().map(|i| &self.defs[*i]);
        self.defs[self.default_defs..].iter().chain(redefined).for_each(|d| _ = reads(&d.body));
        defined.into_iter().filter(|i| !read.contains(i)).map(|i| var(i).shown()).collect()
    }
}

fn seq_warnings(tops: &[(String, super::check::Uses)], drops: &[Vec<Dropped>], out: &mut Vec<String>) {
    for ((name, top), drops) in tops.iter().zip(drops) {
        let at = |w: String| if name.is_empty() { w } else { format!("{name}: {w}") };
        out.extend(Dropped::shown(drops, top).iter().map(|v| at(format!("{v} does not read the previous step's output, which is dropped"))));
        out.extend(top.idle_cases.iter().map(|c| at(format!("the branch _ of case takes no value: {c}"))));
        out.extend(top.idle_value.iter().map(|v| at(format!("{v} gives a value nobody reads"))));
    }
}

/// The warnings of the local variables of a def body or of the program's top-level statements,
/// `uses`, each written by `at`: one bound and never read (where `unread`; a session's later
/// statements may read it), one bound again or assigned again before a read, and a new one, not
/// of `params`, named nearly as a global variable of `globals`. The names a session's earlier
/// statements bound get none. Each kind apart, in that order.
fn locals<'a>(uses: &super::check::Uses, params: &[Sym], unread: bool, prefixes: &std::cell::OnceCell<Prefixes<'a>>, globals: &[&'a str], at: &dyn Fn(String) -> String) -> [Vec<String>; 3] {
    let mut out: [Vec<String>; 3] = Default::default();
    let bound = &uses.bound[uses.earlier..];
    if unread {
        let reads: rustc_hash::FxHashSet<&Name> = uses.reads.iter().collect();
        let mut never: Vec<&Name> = bound.iter().filter(|r| !reads.contains(r)).collect();
        never.dedup();
        out[0].extend(never.into_iter().map(|r| at(format!("{} {} is bound and never read", uses.kind(*r), r.written()))));
    }
    let mut dead: Vec<&Name> = Vec::new();
    let mut seen: rustc_hash::FxHashSet<std::borrow::Cow<'static, str>> = Default::default();
    for r in &uses.dead {
        if seen.insert(r.written()) {
            dead.push(r);
        }
    }
    out[1].extend(dead.iter().map(|r| at(format!("{} {} is bound again before its value is read", uses.kind(**r), r.written()))));
    out[1].extend(uses.idle_assign.iter().map(|t| at(format!("{} {t} is bound and never read", uses.kind_text(t)))));
    out[1].extend(uses.reassigned.iter().map(|v| at(format!("{v} is assigned again before anything reads it"))));
    let earlier = &uses.bound[..uses.earlier];
    let params: rustc_hash::FxHashSet<Name> = params.iter().map(|p| (*p).into()).collect();
    let named = bound.iter().filter(|r| !params.contains(r) && !earlier.contains(r));
    let mut named: Vec<(std::borrow::Cow<str>, &Name)> = named.map(|r| (r.written(), r)).collect();
    named.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.to_string().cmp(&b.1.to_string())));
    named.dedup_by(|a, b| a.0 == b.0);
    for (r, bound) in named {
        if let Some(g) = prefixes.get_or_init(|| Prefixes::of(globals.iter().copied())).first(&r) {
            out[2].push(at(format!("{} {r} is a new local variable; did you mean {g}?", uses.kind(*bound))));
        }
    }
    out
}

/// Names as a tree of their prefixes, each with its place among those given: a walk for the ones a
/// name may be a typo of leaves all names of a prefix too far from it at once.
struct Prefixes<'a> {
    names: Vec<(&'a str, usize)>,
    /// By text; the first is the empty prefix.
    nodes: Vec<Prefix>,
}

struct Prefix {
    last: char,
    chars: usize,
    /// The first node after all that start with it.
    past: usize,
    name: Option<usize>,
}

/// The distances of a prefix of so many characters, `d`, to those of `d - MOST` to `d + MOST`
/// characters of the name looked for.
type Near = [u8; 2 * MOST + 1];
const MOST: usize = 2;
const FAR: u8 = u8::MAX / 2;

impl<'a> Prefixes<'a> {
    fn of(names: impl Iterator<Item = &'a str>) -> Prefixes<'a> {
        let mut names: Vec<(&str, usize)> = names.enumerate().map(|(i, n)| (n, i)).collect();
        names.sort_unstable();
        names.dedup_by_key(|(n, _)| *n);
        let mut nodes = vec![Prefix { last: '\0', chars: 0, past: 0, name: None }];
        let mut open = vec![0];
        for (k, (n, _)) in names.iter().enumerate() {
            let kept = open[1..].iter().zip(n.chars()).take_while(|(o, c)| nodes[**o].last == *c).count();
            for o in open.drain(kept + 1..) {
                nodes[o].past = nodes.len();
            }
            for (chars, last) in n.chars().enumerate().skip(kept) {
                open.push(nodes.len());
                nodes.push(Prefix { last, chars: chars + 1, past: 0, name: None });
            }
            nodes[open[open.len() - 1]].name = Some(k);
        }
        for o in open {
            nodes[o].past = nodes.len();
        }
        Prefixes { names, nodes }
    }

    /// The nearest name `n` may be a typo of, the first by text of those as near.
    fn nearest(&self, n: &str) -> Option<&'a str> {
        (1..=most_edits(n)?).find_map(|most| self.walk(n, most).next().map(|(g, _)| g))
    }

    /// The first of the names given that `n` may be a typo of.
    fn first(&self, n: &str) -> Option<&'a str> {
        self.walk(n, most_edits(n)?).min_by_key(|(_, i)| *i).map(|(g, _)| g)
    }

    /// The names `n` may be a typo of by `most` edits or fewer, by their text.
    fn walk(&self, n: &str, most: usize) -> impl Iterator<Item = (&'a str, usize)> {
        let (bytes, longest) = (n.len(), most_edits(n).unwrap_or(0));
        let n: Vec<char> = n.chars().collect();
        let mut rows: Vec<Near> = vec![std::array::from_fn(|o| if o < MOST || o - MOST > n.len() { FAR } else { (o - MOST) as u8 })];
        let mut at = 1;
        std::iter::from_fn(move || {
            while let Some(p) = self.nodes.get(at) {
                let above = rows[p.chars - 1];
                let mut row = [FAR; 2 * MOST + 1];
                for o in 0..row.len() {
                    // The characters of `n` it is the distance to.
                    let Some(j) = (p.chars + o).checked_sub(MOST).filter(|j| *j <= n.len()) else { continue };
                    let same = if j == 0 { FAR } else { above[o] + u8::from(n[j - 1] != p.last) };
                    let more = above.get(o + 1).map_or(FAR, |d| d + 1);
                    let less = if o == 0 { FAR } else { row[o - 1] + 1 };
                    row[o] = same.min(more).min(less).min(FAR);
                }
                if row.iter().all(|d| usize::from(*d) > most) {
                    at = p.past;
                    continue;
                }
                at += 1;
                rows.truncate(p.chars);
                rows.push(row);
                let whole = (n.len() + MOST).checked_sub(p.chars).and_then(|o| row.get(o)).is_some_and(|d| (1..=most).contains(&usize::from(*d)));
                if let Some(k) = p.name.filter(|_| whole) {
                    let (g, place) = self.names[k];
                    if bytes.abs_diff(g.len()) <= longest {
                        return Some((g, place));
                    }
                }
            }
            None
        })
    }
}

/// The error `said` about the unknown name `n`, with the module that has it where the program
/// does not open it (`names::Space::hint`), else `; did you mean X?` for the nearest of `known`
/// it may be a typo of.
pub fn unknown<'k>(said: String, n: &str, known: impl IntoIterator<Item = &'k str>) -> String {
    if let Some(h) = crate::parse::names::with(|s| s.hint(n)) {
        return format!("{said}; {h}");
    }
    match nearest(n, known) {
        Some(g) => format!("{said}; did you mean {}?", crate::parse::lexer::shown_name(g)),
        None => said,
    }
}

/// The nearest of `known` the name `n` may be a typo of.
pub(crate) fn nearest<'k>(n: &str, known: impl IntoIterator<Item = &'k str>) -> Option<&'k str> {
    Prefixes::of(known.into_iter()).nearest(n)
}

/// The edits that make the name `n` a likely typo of another: 1 for names of 3 or 4 bytes, up to 2
/// for longer ones.
fn most_edits(n: &str) -> Option<usize> {
    match n.len() {
        _ if n.contains('#') => None,
        0..=2 => None,
        3 | 4 => Some(1),
        _ => Some(MOST),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edits(a: &[char], b: &[char]) -> usize {
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for (i, x) in a.iter().enumerate() {
            let above = std::mem::replace(&mut row, vec![i + 1]);
            for (j, y) in b.iter().enumerate() {
                row.push((above[j] + usize::from(x != y)).min(above[j + 1] + 1).min(row[j] + 1));
            }
        }
        row[b.len()]
    }

    #[test]
    fn a_walk_finds_the_names_a_full_search_does() {
        let mut seed = 7u64;
        let mut below = |n: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) % n
        };
        for round in 0..60 {
            let letters = [&['a', 'b'][..], &['a', 'b', 'c', '1', 'é', '式']][round % 2];
            let mut name = |longest| (0..=below(longest)).map(|_| letters[below(letters.len() as u64) as usize]).collect::<String>();
            let known: Vec<String> = (0..60).map(|_| name(8)).collect();
            let prefixes = Prefixes::of(known.iter().map(String::as_str));
            for n in (0..40).map(|_| name(8)) {
                let far = |g: &str| {
                    let most = most_edits(&n).filter(|m| n.len().abs_diff(g.len()) <= *m)?;
                    Some(edits(&n.chars().collect::<Vec<_>>(), &g.chars().collect::<Vec<_>>())).filter(|d| (1..=most).contains(d))
                };
                let near = known.iter().filter_map(|g| far(g).map(|d| (d, g.as_str()))).min().map(|(_, g)| g);
                assert_eq!(prefixes.nearest(&n), near, "{n} in {known:?}");
                assert_eq!(prefixes.first(&n), known.iter().map(String::as_str).find(|g| far(g).is_some()), "{n} in {known:?}");
            }
        }
    }
}
