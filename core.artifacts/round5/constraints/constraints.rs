pub fn next(mut a:String,mut b:String) {
    let mut s=&mut a;
    let h=s;
    s=&mut b;
    drop(h);
}
pub fn shared(mut a:String,mut b:String) {
    let mut s=&a;
    let h=s;
    s=&b;
    let n=h.len();
}
pub fn left(mut x:String) {
    let p=(&mut x,7);
    drop(p.0);
    let n=p.1;
}
pub fn direct(mut x:String) {
    let p=(&mut x,7);
    let n=p.1;
    p.0.clear();
}
pub fn kept(mut a:String,mut b:String) {
    let mut s=&mut a;
    let h=s;
    s=&mut b;
    let p=(&mut *s,&mut *h);
    drop(p);
}
pub fn untied(mut a:String,mut b:String) {
    let s=&mut a;
    let h=s;
    let s=&mut b;
    b.clear();
    drop(h);
}
