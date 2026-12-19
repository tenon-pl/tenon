//! An argument of a Rust library function whose declared type holds a type variable or a sum in
//! other types (`[a]`, `light?`), where a type parameter of the function may stand for it. Of such
//! a type parameter several conversions make a value (`Arc<str>` a `&str` or a `String`), so rustc
//! infers none. `Fit` reads what the function takes there, and the first of these that gives it is
//! used: the value as compiled code holds it, a reference to it or to its parts (`Whole`), one made
//! of it in which such a part is as compiled code holds it (`ByValue`), the conversions of any
//! other argument (`Converted`).

use std::marker::PhantomData;
use super::{AsIs, Carrying, Deep, Error, Form, FormDeep, FormOut, FormOwned, Given, Owned, Part, Pass};

/// A value of type `T` given as it is, by value: of a type variable, a sum or a function (`Form`).
pub struct ByValue<T>(PhantomData<T>);

impl<T> Form for ByValue<T> {
    type Held = T;
}

impl<T> FormOut<T> for ByValue<T> {
    #[inline(always)]
    fn out_of(a: T) -> T {
        a
    }
}

impl<'a, T: Clone> FormOut<&'a T> for ByValue<T> {
    #[inline(always)]
    fn out_of(a: &'a T) -> T {
        a.clone()
    }
}

/// `FormPart` by the form: it makes an `A`. The form is known where `A` is the type parameter of a
/// function, which rustc infers where one implementation fits and never as the type that implements.
pub trait Makes<'a, A>: Form {
    fn make(x: &'a Self::Held) -> A;
}

/// `FormDeep` by the form, as `Makes`.
pub trait MakesDeep<'a, A>: Form {
    type Store: Default;
    fn make_deep(x: &'a Self::Held, s: &'a mut Self::Store) -> A;
}

/// `FormOwned` by the form, as `Makes`.
pub trait MakesOwned<A>: Form {
    fn make_owned(x: Self::Held, name: &str) -> Result<A, Error>;
}

impl<'a, A, F: Makes<'a, A>> MakesDeep<'a, A> for F {
    type Store = ();
    #[inline(always)]
    fn make_deep(x: &'a F::Held, _: &'a mut ()) -> A {
        F::make(x)
    }
}

impl<'a, T: Clone + 'a> Makes<'a, T> for ByValue<T> {
    #[inline(always)]
    fn make(x: &'a T) -> T {
        x.clone()
    }
}

impl<T> MakesOwned<T> for ByValue<T> {
    #[inline(always)]
    fn make_owned(x: T, _: &str) -> Result<T, Error> {
        Ok(x)
    }
}

impl<'a, X: 'a, A: Part<'a, X>> Makes<'a, A> for AsIs<X> {
    #[inline(always)]
    fn make(x: &'a X) -> A {
        A::part(x)
    }
}

impl<X, A: Owned<X>> MakesOwned<A> for AsIs<X> {
    #[inline(always)]
    fn make_owned(x: X, name: &str) -> Result<A, Error> {
        A::owned(x, name)
    }
}

impl<'a, T: Clone + 'a> Makes<'a, T> for Carrying<T> {
    #[inline(always)]
    fn make(x: &'a T) -> T {
        x.clone()
    }
}

impl<'a, T: 'a> Makes<'a, &'a T> for Carrying<T> {
    #[inline(always)]
    fn make(x: &'a T) -> &'a T {
        x
    }
}

impl<T> MakesOwned<T> for Carrying<T> {
    #[inline(always)]
    fn make_owned(x: T, _: &str) -> Result<T, Error> {
        Ok(x)
    }
}

impl<'a, A, F: Makes<'a, A>> Makes<'a, Option<A>> for Option<F>
where
    F::Held: 'a,
{
    #[inline(always)]
    fn make(x: &'a Option<F::Held>) -> Option<A> {
        x.as_ref().map(F::make)
    }
}

impl<A, F: MakesOwned<A>> MakesOwned<Option<A>> for Option<F> {
    #[inline(always)]
    fn make_owned(x: Option<F::Held>, name: &str) -> Result<Option<A>, Error> {
        x.map(|x| F::make_owned(x, name)).transpose()
    }
}

impl<'a, A, B, F: Makes<'a, A>, G: Makes<'a, B>> Makes<'a, Result<A, B>> for Result<F, G>
where
    F::Held: 'a,
    G::Held: 'a,
{
    #[inline(always)]
    fn make(x: &'a Result<F::Held, G::Held>) -> Result<A, B> {
        x.as_ref().map(F::make).map_err(G::make)
    }
}

impl<'a, A: 'a, B: 'a, F: Makes<'a, A>, G: Makes<'a, B>> MakesDeep<'a, &'a Result<A, B>> for Result<F, G>
where
    F::Held: 'a,
    G::Held: 'a,
{
    type Store = Option<Result<A, B>>;
    #[inline(always)]
    fn make_deep(x: &'a Result<F::Held, G::Held>, s: &'a mut Option<Result<A, B>>) -> &'a Result<A, B> {
        s.insert(x.as_ref().map(F::make).map_err(G::make))
    }
}

impl<A, B, F: MakesOwned<A>, G: MakesOwned<B>> MakesOwned<Result<A, B>> for Result<F, G> {
    #[inline(always)]
    fn make_owned(x: Result<F::Held, G::Held>, name: &str) -> Result<Result<A, B>, Error> {
        Ok(match x {
            Ok(x) => Ok(F::make_owned(x, name)?),
            Err(e) => Err(G::make_owned(e, name)?),
        })
    }
}

/// `Makes` of a part of a result that the function borrows: of a type variable a reference to the value.
pub trait Lends<'a, A>: Form {
    fn lend(x: &'a Self::Held) -> A;
}

impl<'a, T: 'a> Lends<'a, &'a T> for ByValue<T> {
    #[inline(always)]
    fn lend(x: &'a T) -> &'a T {
        x
    }
}

impl<'a, X: 'a, A: Part<'a, X>> Lends<'a, A> for AsIs<X> {
    #[inline(always)]
    fn lend(x: &'a X) -> A {
        A::part(x)
    }
}

macro_rules! make_tuples {
    ($(($($f:ident $a:ident $k:tt),*)),*) => {$(
        impl<'a, $($a, $f: Makes<'a, $a>),*> Makes<'a, ($($a,)*)> for ($($f,)*)
        where
            $($f::Held: 'a),*
        {
            #[inline(always)]
            fn make(x: &'a ($($f::Held,)*)) -> ($($a,)*) {
                ($($f::make(&x.$k),)*)
            }
        }
        impl<$($a, $f: MakesOwned<$a>),*> MakesOwned<($($a,)*)> for ($($f,)*) {
            #[inline(always)]
            fn make_owned(x: ($($f::Held,)*), name: &str) -> Result<($($a,)*), Error> {
                Ok(($($f::make_owned(x.$k, name)?,)*))
            }
        }
    )*};
}

make_tuples!(
    (F0 A0 0),
    (F0 A0 0, F1 A1 1),
    (F0 A0 0, F1 A1 1, F2 A2 2),
    (F0 A0 0, F1 A1 1, F2 A2 2, F3 A3 3),
    (F0 A0 0, F1 A1 1, F2 A2 2, F3 A3 3, F4 A4 4),
    (F0 A0 0, F1 A1 1, F2 A2 2, F3 A3 3, F4 A4 4, F5 A5 5),
    (F0 A0 0, F1 A1 1, F2 A2 2, F3 A3 3, F4 A4 4, F5 A5 5, F6 A6 6),
    (F0 A0 0, F1 A1 1, F2 A2 2, F3 A3 3, F4 A4 4, F5 A5 5, F6 A6 6, F7 A7 7),
    (F0 A0 0, F1 A1 1, F2 A2 2, F3 A3 3, F4 A4 4, F5 A5 5, F6 A6 6, F7 A7 7, F8 A8 8),
    (F0 A0 0, F1 A1 1, F2 A2 2, F3 A3 3, F4 A4 4, F5 A5 5, F6 A6 6, F7 A7 7, F8 A8 8, F9 A9 9),
    (F0 A0 0, F1 A1 1, F2 A2 2, F3 A3 3, F4 A4 4, F5 A5 5, F6 A6 6, F7 A7 7, F8 A8 8, F9 A9 9, F10 A10 10),
    (F0 A0 0, F1 A1 1, F2 A2 2, F3 A3 3, F4 A4 4, F5 A5 5, F6 A6 6, F7 A7 7, F8 A8 8, F9 A9 9, F10 A10 10, F11 A11 11)
);

/// A parameter made of the compiled value `x` of type `T` without converting what it holds: a
/// reference to it; a library implements it for what its own types with type parameters are
/// borrowed or copied as (std's lists: a slice, a `Vec`).
pub trait Whole<'a, T>: Sized {
    fn whole(x: &'a T) -> Self;
}

impl<'a, T> Whole<'a, T> for &'a T {
    #[inline(always)]
    fn whole(x: &'a T) -> &'a T {
        x
    }
}

/// The parameter of a Rust function of type `P` for a value of the compiled type `X` and the form
/// `Fo`, converted by `H` where nothing else fits (`Converted`).
pub struct Fit<P, X, Fo, H>(PhantomData<(P, X, Fo, H)>);

impl<P, X, Fo, H> Clone for Fit<P, X, Fo, H> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}

impl<P, X, Fo, H> Copy for Fit<P, X, Fo, H> {}

/// Written in the place of the argument, in a block that a value of type `P` leaves too, which tells
/// rustc `P` before it looks for a method (`made`, `given` of a value held in an `Rc`, and `owned` where `P`
/// is a `&mut`):
/// `'fit: { let f = rt::fit::<_, X, Fo, H>(); if false { break 'fit f.taken() } (&&&&f).made(&x, s) }`.
#[inline(always)]
pub fn fit<P, X, Fo, H>() -> Fit<P, X, Fo, H> {
    Fit(PhantomData)
}

impl<P, X, Fo, H> Fit<P, X, Fo, H> {
    pub fn taken(self) -> P {
        unreachable!("only its type is read")
    }
}

// Method lookup takes the first of these that the parameter fits, from the most references.

pub trait AsHeld<X> {
    fn made(self, x: &X, _: &mut ()) -> X;
}

impl<X: Clone, Fo, H> AsHeld<X> for &&&&Fit<X, X, Fo, H> {
    #[inline(always)]
    fn made(self, x: &X, _: &mut ()) -> X {
        x.clone()
    }
}

pub trait AsWhole<'a, P, X> {
    fn made(self, x: &'a X, _: &mut ()) -> P;
}

impl<'a, P: Whole<'a, X>, X, Fo, H> AsWhole<'a, P, X> for &&&Fit<P, X, Fo, H> {
    #[inline(always)]
    fn made(self, x: &'a X, _: &mut ()) -> P {
        P::whole(x)
    }
}

pub trait AsForm<'a, P, X> {
    type Store;
    fn made(self, x: &'a X, s: &'a mut Self::Store) -> P;
}

impl<'a, P, X, Fo: MakesDeep<'a, P, Held = X>, H> AsForm<'a, P, X> for &&Fit<P, X, Fo, H> {
    type Store = Fo::Store;
    #[inline(always)]
    fn made(self, x: &'a X, s: &'a mut Fo::Store) -> P {
        Fo::make_deep(x, s)
    }
}

pub trait GivenHeld<X> {
    fn given(self, x: X, _: &mut (), name: &str) -> Result<X, Error>;
}

impl<X, Fo, H> GivenHeld<X> for &&&&Fit<X, X, Fo, H> {
    #[inline(always)]
    fn given(self, x: X, _: &mut (), _: &str) -> Result<X, Error> {
        Ok(x)
    }
}

pub trait GivenForm<P, X> {
    fn given(self, x: X, _: &mut (), name: &str) -> Result<P, Error>;
}

impl<P, X, Fo: MakesOwned<P, Held = X>, H> GivenForm<P, X> for &&Fit<P, X, Fo, H> {
    #[inline(always)]
    fn given(self, x: X, _: &mut (), name: &str) -> Result<P, Error> {
        Fo::make_owned(x, name)
    }
}

pub trait OwnedHeld<X> {
    fn owned(self, x: X, name: &str) -> Result<X, Error>;
}

impl<X, Fo, H> OwnedHeld<X> for &&&&Fit<&mut X, X, Fo, H> {
    #[inline(always)]
    fn owned(self, x: X, _: &str) -> Result<X, Error> {
        Ok(x)
    }
}

pub trait OwnedForm<A, X> {
    fn owned(self, x: X, name: &str) -> Result<A, Error>;
}

impl<A, X, Fo: MakesOwned<A, Held = X>, H> OwnedForm<A, X> for &&Fit<&mut A, X, Fo, H> {
    #[inline(always)]
    fn owned(self, x: X, name: &str) -> Result<A, Error> {
        Fo::make_owned(x, name)
    }
}

/// `Option<&T>` of an `Option<T>`, `Result<&T, &E>` of a `Result<T, E>`.
pub trait AsParts<'a, P, X> {
    fn made(self, x: &'a X, _: &mut ()) -> P;
}

impl<'a, X, Y, A, B, F: Lends<'a, A, Held = X>, G: Lends<'a, B, Held = Y>, H> AsParts<'a, Result<A, B>, Result<X, Y>> for &Fit<Result<A, B>, Result<X, Y>, Result<F, G>, H> {
    #[inline(always)]
    fn made(self, x: &'a Result<X, Y>, _: &mut ()) -> Result<A, B> {
        x.as_ref().map(F::lend).map_err(G::lend)
    }
}

impl<'a, T, Fo, H> AsParts<'a, Option<&'a T>, Option<T>> for &Fit<Option<&'a T>, Option<T>, Fo, H> {
    #[inline(always)]
    fn made(self, x: &'a Option<T>, _: &mut ()) -> Option<&'a T> {
        x.as_ref()
    }
}

pub trait AsConverted<P, X, H> {
    fn made<'a>(self, x: &'a X, s: &'a mut P::Store) -> P
    where
        P: Converted<'a, X, H>;
    fn given<'a>(self, x: X, s: &'a mut P::Store, name: &str) -> Result<P, Error>
    where
        P: Given<'a, X>;
    fn owned<A>(self, x: X, name: &str) -> Result<A, Error>
    where
        A: ConvertedOwned<X, H>;
}

impl<P, X, Fo, H> AsConverted<P, X, H> for Fit<P, X, Fo, H> {
    #[inline(always)]
    fn made<'a>(self, x: &'a X, s: &'a mut P::Store) -> P
    where
        P: Converted<'a, X, H>,
    {
        P::converted(x, s)
    }
    #[inline(always)]
    fn given<'a>(self, x: X, s: &'a mut P::Store, name: &str) -> Result<P, Error>
    where
        P: Given<'a, X>,
    {
        P::given(x, s, name)
    }
    #[inline(always)]
    fn owned<A>(self, x: X, name: &str) -> Result<A, Error>
    where
        A: ConvertedOwned<X, H>,
    {
        A::converted(x, name)
    }
}

/// The conversions by `Pass` and `Owned`, by `Deep`, and by the form `Fo`.
pub struct ByPass;
pub struct ByDeep;
pub struct ByParts<Fo>(PhantomData<Fo>);

/// A parameter made of the compiled value `x` by the conversion `H`.
pub trait Converted<'a, X, H>: Sized {
    type Store: Default;
    fn converted(x: &'a X, s: &'a mut Self::Store) -> Self;
}

impl<'a, X, P: Pass<'a, X>> Converted<'a, X, ByPass> for P {
    type Store = P::Store;
    #[inline(always)]
    fn converted(x: &'a X, s: &'a mut P::Store) -> P {
        P::pass(x, s)
    }
}

impl<'a, X, P: Deep<'a, X>> Converted<'a, X, ByDeep> for P {
    type Store = P::Store;
    #[inline(always)]
    fn converted(x: &'a X, s: &'a mut P::Store) -> P {
        P::deep(x, s)
    }
}

impl<'a, Fo: Form, P: FormDeep<'a, Fo>> Converted<'a, Fo::Held, ByParts<Fo>> for P {
    type Store = P::Store;
    #[inline(always)]
    fn converted(x: &'a Fo::Held, s: &'a mut P::Store) -> P {
        P::deep_of(x, s)
    }
}

/// The value of a `@mut` parameter made of the compiled value `x` by the conversion `H`.
pub trait ConvertedOwned<X, H>: Sized {
    fn converted(x: X, name: &str) -> Result<Self, Error>;
}

impl<X, P: Owned<X>> ConvertedOwned<X, ByPass> for P {
    #[inline(always)]
    fn converted(x: X, name: &str) -> Result<P, Error> {
        P::owned(x, name)
    }
}

impl<Fo: Form, P: FormOwned<Fo>> ConvertedOwned<Fo::Held, ByParts<Fo>> for P {
    #[inline(always)]
    fn converted(x: Fo::Held, name: &str) -> Result<P, Error> {
        P::owned_of(x, name)
    }
}
