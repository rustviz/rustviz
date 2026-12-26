use std::ops::{Deref,Index};
struct Fields { a:String, b:i32 }
struct Wrapped(Fields);
impl Deref for Wrapped {
    type Target=Fields;
    fn deref(&self)->&Fields {&self.0}
}
impl Index<usize> for Wrapped {
    type Output=String;
    fn index(&self,_:usize)->&String {&self.a}
}
fn parts(mut x:Wrapped) {
    let a=&x.a;
    let b=x.b;
    drop(a);
    let t=&x[0];
    drop(t);
    let v=x.0.a;
}
fn hidden(x:Wrapped) {
    let read=|| x.a.len();
    let _=read();
}
fn parent(x:(Wrapped,i32)) {
    let a=&x.0.a;
    let t=&*x.0;
    drop(a);
}
fn local(v:Option<Wrapped>) {
    match v {
        Some(x) => drop(&*x),
        None => (),
    }
}
