//! A value that neighbours share while it is the same.
//!
//! The facts and the table keep the state of every column at every point of
//! a function. From one point to the next almost all of it is the same: a
//! map that is equal to the one at the point before is that one.
use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Shared<T>(Rc<T>);

impl<T> Clone for Shared<T> { fn clone(&self) -> Self { Shared(Rc::clone(&self.0)) } }
impl<T> Deref for Shared<T> { type Target = T; fn deref(&self) -> &T { &self.0 } }
/// (Whoever changes it gets a copy of its own.)
impl<T: Clone> DerefMut for Shared<T> { fn deref_mut(&mut self) -> &mut T { Rc::make_mut(&mut self.0) } }
impl<T> From<T> for Shared<T> { fn from(value: T) -> Self { Shared(Rc::new(value)) } }
impl<T> Shared<T> {
    /// They are one already.
    pub(crate) fn same(&self, other: &Self) -> bool { Rc::ptr_eq(&self.0, &other.0) }
}
impl<T: PartialEq> Shared<T> {
    /// Is the other from now on, if both are equal.
    pub(crate) fn join(&mut self, other: &Self) { self.join_if(other, |_, _| true) }
    /// The same for a type whose `==` leaves something out (`liveness::Live`
    /// is equal to any other): `alike` says whether that is the same too.
    pub(crate) fn join_if(&mut self, other: &Self, alike: impl Fn(&T, &T) -> bool) {
        if !Rc::ptr_eq(&self.0, &other.0) && self.0 == other.0 && alike(&self.0, &other.0) { self.0 = Rc::clone(&other.0); }
    }
}
impl<A, T: FromIterator<A>> FromIterator<A> for Shared<T> { fn from_iter<I: IntoIterator<Item = A>>(all: I) -> Self { all.into_iter().collect::<T>().into() } }
impl<'a, K, V> IntoIterator for &'a Shared<BTreeMap<K, V>> {
    type Item = (&'a K, &'a V);
    type IntoIter = std::collections::btree_map::Iter<'a, K, V>;
    fn into_iter(self) -> Self::IntoIter { self.0.iter() }
}
impl<'a, K> IntoIterator for &'a Shared<BTreeSet<K>> {
    type Item = &'a K;
    type IntoIter = std::collections::btree_set::Iter<'a, K>;
    fn into_iter(self) -> Self::IntoIter { self.0.iter() }
}
impl<T: serde::Serialize> serde::Serialize for Shared<T> { fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { (**self).serialize(s) } }
