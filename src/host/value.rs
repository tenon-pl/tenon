//! Foreign values: Rust values of a library that the language holds, passes and puts in
//! lists without knowing what they are.

use std::any::Any;
use std::rc::Rc;

/// A library's Rust type as a value of the language: `same` tells equal elements apart in
/// lists (`distinct`, `first`), `show` writes one for `print`.
pub trait Foreign: Any {
    /// The name the library registers the type by (`sym`).
    const NAME: &'static str;
    fn same(&self, o: &Self) -> bool;
    fn show(&self) -> String;
    /// The name of its type, `NAME` unless one Rust type holds values of several (`rt::Held`).
    fn type_name(&self) -> &'static str {
        Self::NAME
    }
}

/// The object-safe form of `Foreign`.
trait Object: Any {
    fn same_as(&self, o: &dyn Object) -> bool;
    fn show(&self) -> String;
    fn type_name(&self) -> &'static str;
}

impl<T: Foreign> Object for T {
    fn same_as(&self, o: &dyn Object) -> bool {
        (o as &dyn Any).downcast_ref::<T>().is_some_and(|o| self.same(o))
    }

    fn show(&self) -> String {
        Foreign::show(self)
    }

    fn type_name(&self) -> &'static str {
        Foreign::type_name(self)
    }
}

/// A foreign value, shared.
#[derive(Clone)]
pub struct Obj(Rc<Held>);

/// `None` only once it is moved out.
struct Held(Option<Box<dyn Object>>);

impl Held {
    #[inline]
    fn get(&self) -> &dyn Object {
        &**self.0.as_ref().expect("a value not moved out")
    }
}

impl Drop for Held {
    #[inline]
    fn drop(&mut self) {
        crate::interp::eval::drop_deep(&mut self.0, || None);
    }
}

impl Obj {
    #[inline]
    pub fn new<T: Foreign>(v: T) -> Obj {
        Obj(Rc::new(Held(Some(Box::new(v)))))
    }

    #[inline]
    pub fn get<T: Foreign>(&self) -> Option<&T> {
        (self.0.get() as &dyn Any).downcast_ref::<T>()
    }

    /// Its value of type `T`, moved out where nothing else holds it.
    #[inline]
    pub(crate) fn take<T: Foreign + Clone>(self) -> T {
        let found = match Rc::try_unwrap(self.0) {
            Ok(mut b) => b.0.take().and_then(|b| (b as Box<dyn Any>).downcast::<T>().ok()).map(|b| *b),
            Err(rc) => (rc.get() as &dyn Any).downcast_ref::<T>().cloned(),
        };
        found.unwrap_or_else(|| unreachable!("a value of type {}, which the check gives", T::NAME))
    }

    /// Whether nothing else holds it.
    #[inline]
    pub fn only(&self) -> bool {
        Rc::strong_count(&self.0) == 1
    }

    /// Values of one type its `same` takes for equal, as compiled code compares them.
    #[inline]
    pub fn same(&self, o: &Obj) -> bool {
        self.0.get().same_as(o.0.get())
    }

    pub fn show(&self) -> String {
        self.0.get().show()
    }

    /// The name of its type.
    pub fn type_name(&self) -> &'static str {
        self.0.get().type_name()
    }
}
