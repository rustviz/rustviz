struct Key;
trait Info { type Value; }
struct A;
impl Info for A { type Value=String; }
struct Row<T:Info> { key: Key, value:T::Value }
fn concrete(r:Row<A>){ drop(r.key); }
fn special<T:Info<Value=String>>(r:Row<T>){ drop(r.key); }
fn generic<T:Info>(r:Row<T>){ drop(r.key); }
fn borrow<T:Info>(r:Row<T>){drop(r.key);drop(&r.value);}
fn trivial<T:Info<Value=i32>>(r:Row<T>) {drop(r.key);}
