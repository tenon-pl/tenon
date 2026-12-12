//! Values that stay in the thread that made them, held by Python objects any thread may use or
//! drop.

use pyo3::PyResult;
use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::marker::PhantomData;
use std::mem::ManuallyDrop;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// The values dropped in other threads, which their own thread frees.
type Dropped = Mutex<Vec<u64>>;

/// The values of a thread by number. `ManuallyDrop`: one still here when the thread ends is never
/// freed, since freeing it then may read thread-local tables already gone.
#[derive(Default)]
struct Table {
    values: HashMap<u64, ManuallyDrop<Rc<dyn Any>>>,
    next: u64,
    dropped: Arc<Dropped>,
}

thread_local! {
    static TABLE: RefCell<Table> = RefCell::default();
}

/// The place of a `T` in the table of the thread that made it.
pub(crate) struct ThreadBound<T> {
    at: u64,
    /// The `dropped` of that thread, which tells the thread apart from every other.
    home: Arc<Dropped>,
    of: PhantomData<fn() -> T>,
}

impl<T: 'static> ThreadBound<T> {
    pub(crate) fn new(value: T) -> ThreadBound<T> {
        free_dropped();
        TABLE.with_borrow_mut(|t| {
            let at = t.next;
            t.next += 1;
            t.values.insert(at, ManuallyDrop::new(Rc::new(value)));
            ThreadBound { at, home: t.dropped.clone(), of: PhantomData }
        })
    }

    /// The value; `tenon.Error` in another thread than its own, which names the Python class `class`.
    pub(crate) fn get(&self, class: &str) -> PyResult<Rc<T>> {
        free_dropped();
        let value = TABLE.with_borrow(|t| Arc::ptr_eq(&t.dropped, &self.home).then(|| Rc::clone(&t.values[&self.at])));
        match value {
            Some(v) => Ok(v.downcast().expect("a value of the type it was made with")),
            None => Err(crate::Error::new_err(format!("a tenon.{class} is used only in the thread that made it"))),
        }
    }
}

impl<T> Drop for ThreadBound<T> {
    fn drop(&mut self) {
        let own = TABLE.try_with(|t| {
            let mut t = t.borrow_mut();
            Arc::ptr_eq(&t.dropped, &self.home).then(|| t.values.remove(&self.at))
        });
        match own {
            Ok(Some(value)) => drop(value.map(ManuallyDrop::into_inner)),
            _ => self.home.lock().unwrap_or_else(|e| e.into_inner()).push(self.at),
        }
    }
}

/// Frees the values of this thread dropped in other threads since it last made or used one.
fn free_dropped() {
    let freed: Vec<_> = TABLE.with_borrow_mut(|t| {
        let dropped = std::mem::take(&mut *t.dropped.lock().unwrap_or_else(|e| e.into_inner()));
        dropped.iter().filter_map(|at| t.values.remove(at)).collect()
    });
    freed.into_iter().for_each(|v| drop(ManuallyDrop::into_inner(v)));
}
