fn later(mut x:String,mut y:String) {
    let mut r=&mut x;
    let p=&mut *r;
    r=&mut y;
    drop(p);
    let _=r.len();
    x.clear();
}
fn earlier(mut x:String,mut y:String) {
    let mut r=&mut x;
    let p=&mut *r;
    r=&mut y;
    let _=r.len();
    drop(p);
    x.clear();
}
