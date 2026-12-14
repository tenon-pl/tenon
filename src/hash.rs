//! Hash tables with rustc-hash's FxHash, for tables that need no resistance to chosen keys.

pub type FastMap<K, V> = rustc_hash::FxHashMap<K, V>;

/// A list that tells whether it holds an element without a scan.
#[derive(Clone, Debug)]
pub(crate) struct ListSet<T> {
    list: Vec<T>,
    count: FastMap<T, u32>,
}

impl<T: PartialEq> PartialEq for ListSet<T> {
    fn eq(&self, other: &Self) -> bool {
        self.list == other.list
    }
}

impl<T> Default for ListSet<T> {
    fn default() -> Self {
        ListSet { list: Vec::new(), count: FastMap::default() }
    }
}

impl<T: Copy + Eq + std::hash::Hash> ListSet<T> {
    pub(crate) fn has(&self, x: &T) -> bool {
        self.count.contains_key(x)
    }

    pub(crate) fn push(&mut self, x: T) {
        *self.count.entry(x).or_default() += 1;
        self.list.push(x);
    }

    pub(crate) fn truncate(&mut self, n: usize) {
        while self.list.len() > n {
            let x = self.list.pop().expect("an element");
            match self.count.get_mut(&x) {
                Some(1) => {
                    self.count.remove(&x);
                }
                Some(c) => *c -= 1,
                None => unreachable!("a counted element"),
            }
        }
    }
}

impl<T> ListSet<T> {
    pub(crate) fn as_slice(&self) -> &[T] {
        &self.list
    }

    pub(crate) fn len(&self) -> usize {
        self.list.len()
    }

    pub(crate) fn iter(&self) -> std::slice::Iter<'_, T> {
        self.list.iter()
    }
}

impl<T: Copy + Eq + std::hash::Hash> Extend<T> for ListSet<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, xs: I) {
        xs.into_iter().for_each(|x| self.push(x));
    }
}

impl<T> IntoIterator for ListSet<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.list.into_iter()
    }
}

/// Finds where a list that does not change first has a key: a short list by a scan, a longer one in a
/// table made at the first search.
#[derive(Debug)]
pub(crate) struct Places<K>(std::sync::OnceLock<FastMap<K, usize>>);

impl<K> Default for Places<K> {
    fn default() -> Self {
        Places(Default::default())
    }
}

impl<K: Copy + Eq + std::hash::Hash> Places<K> {
    const SHORT: usize = 16;

    #[inline]
    pub(crate) fn of<T>(&self, list: &[T], key: impl Fn(&T) -> K, k: K) -> Option<usize> {
        if list.len() <= Self::SHORT {
            return list.iter().position(|x| key(x) == k);
        }
        let table = self.0.get_or_init(|| {
            let mut out = FastMap::default();
            list.iter().enumerate().for_each(|(i, x)| _ = out.entry(key(x)).or_insert(i));
            out
        });
        table.get(&k).copied()
    }
}
