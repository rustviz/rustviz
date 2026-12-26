use std::mem::ManuallyDrop;
struct K;
struct Holder { a:String, b:K, c:K, d:Vec<u8> }
fn plain(x:Holder) {
    drop(x.b);
}
fn same(x:Holder,c:bool) {
    if c {drop(x.b)}else{drop(x.b)}
}
fn replaced(mut x:Holder,y:Holder,c:bool) {
    if c {drop(x.b)}else{drop(x.c)}
    x=y;
}
fn arm(x:Holder,c:bool) {
    if c {drop(x.b); return;}
    drop(x.c);
}
fn leave(x:Holder,c:bool) {
    if c {drop(x.b); return;}
}
fn none(x:Holder,c:bool) {
    if c {drop(x.b)}else{drop(x)}
}
fn two(x:Holder,c:bool) {
    if c {drop(x.b)}else{drop(x.a)}
}
fn reset(mut x:Holder,c:bool) {
    if c {drop(x.b)}
    x.b=K;
}
fn manual(x:(ManuallyDrop<String>,String),c:bool) {
    if c {drop(ManuallyDrop::into_inner(x.0))}
}
fn nested(x:(Holder,String)) { drop(x.0.b); }
fn nested_key(x:(Holder,String)) { drop(x.0.c); drop(x.0.a); }
fn boxed(x:Box<(K,String)>) { drop(x.0); }
fn boxed_struct(x:Box<Holder>) { drop(x.b); }
fn outer(x:(String,(K,String))) { drop(x.1.0); }
fn temp() {
    let (k,_)=(K,String::new());
    drop(k);
}
