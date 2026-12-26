use std::ops::{Deref,DerefMut};
struct Shared<T>(T);
impl<T> Deref for Shared<T>{
    type Target=T;
    fn deref(&self)->&T { &self.0 }
}
struct Unique<T>(T);
impl<T> Deref for Unique<T>{
    type Target=T;
    fn deref(&self)->&T { &self.0 }
}
impl<T> DerefMut for Unique<T>{
    fn deref_mut(&mut self)->&mut T { &mut self.0 }
}
fn field(s: Shared<String>) {
    let t=&*s;
    drop(t);
    let out=s.0;
}
fn unique(mut s: Unique<String>) {
    let t=&mut *s;
    t.clear();
    *s=String::new();
    let out=s.0;
}
fn sized_box(s: Box<String>) {
    let t=&*s;
    drop(t);
    let out=*s;
}
fn copied(s:Shared<u32>,p:Unique<&String>) {
    let out=*s;
    let handle=*p;
}
struct Pair { left:String, right:String, status:u32 }
fn projection(p:Shared<Pair>,mut q:Unique<Pair>) {
    let _l=&p.left;
    let _c=p.status;
    let _r=&mut q.right;
    _r.clear();
    let _p=&p.0.right;
}
fn via_ref(p:&Shared<String>, q:&mut Unique<String>) {
    let _a=&**p;
    let _b=&mut **q;
}
fn implicit(s:Shared<String>) {
    let _n=s.len();
}
fn two(p:Shared<Shared<String>>) {
    let _s=&**p;
}
fn bounds<T:Deref<Target=String>,U:Copy,V>(s:T,a:Shared<U>,b:Shared<V>) {
    let _s=&*s;
    let _a=*a;
    let _b=&*b;
}
fn other(s:Shared<String>) {
    let s=Shared(s);
    let t=&*s;
}
fn raw(v:Vec<String>,s:String) {
    let _a=&*v;
    let _b=&*s;
}
fn standard(a:std::rc::Rc<String>, b:std::sync::Arc<String>, c:std::mem::ManuallyDrop<String>) {
    let _a=&*a;
    let _b=&*b;
    let _c=&*c;
}
