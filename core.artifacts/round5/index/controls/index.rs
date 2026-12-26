use std::ops::{Deref,Index,IndexMut};
struct Cell<T>(T);
impl<T> Index<u8> for Cell<T>{
    type Output=T;
    fn index(&self,_:u8)->&T { &self.0 }
}
impl<T> IndexMut<u8> for Cell<T>{
    fn index_mut(&mut self,_:u8)->&mut T { &mut self.0 }
}
struct Wrap<T>(Cell<T>);
impl<T> Deref for Wrap<T>{
    type Target=Cell<T>;
    fn deref(&self)->&Cell<T> { &self.0 }
}
fn generic<T,U:Copy>(mut a:Cell<T>,b:Cell<U>,c:Cell<T>,item:T) {
    let _x=&a[0u8];
    let _y=b[1u8];
    a[2u8]=item;
    drop(c.0);
}
fn layers(a:&Wrap<String>,b:Wrap<i32>) {
    let _a=&a[1u8];
    let _b=b[1u8];
}
fn plain(a:Cell<String>,b:Cell<String>) {
    let _x=&a[2u8];
    let _y=Index::index(&b,2u8);
}
fn choice(o:Option<Cell<String>>) {
    match o {
        Some(c) if c[0u8].is_empty()=>drop(c.0),
        _=>(),
    }
}
