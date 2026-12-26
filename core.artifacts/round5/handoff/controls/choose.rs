fn borrowed(c:bool, a:String,b:String) {
    let r = if c { &a } else { &b };
    drop(r);
}
fn two<'a>(c:bool,x:&'a mut String,y:&'a mut String) {
    let z = loop { if c { break x } else { break y } };
    z.clear();
}
fn moved(c:bool, d:String,e:String) {
    let s = if c { d } else { e };
    drop(s);
}
fn same(c:bool,f:String) {
    let t = if c { &f } else { &f };
    drop(t);
}
fn common(c:bool, g:String,h:String) {
    let r = if c { &g } else { &h };
    let q = &*r;
    drop(q);
}
fn sequence(mut m:String,n:String,p:String) {
    (m,m)=(n,p);
    drop(m);
}
fn nested(k:bool,i:bool,a:String,b:String,c:String) {
    let w = if k { if i { a } else { b } } else { c };
    drop(w);
}
fn called(c:bool,k:String) {
    let a = if c { k } else { String::new() };
    drop(a);
}
fn guarded(c:bool,a:String,b:String) {
    if c {
        let x=&a;
        drop(x);
    } else {
        let y=&b;
        drop(y);
    }
}
