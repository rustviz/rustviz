fn reroute(mut a:String,mut b:String) {
    let mut r=&mut a;
    let p=&mut *r;
    r=&mut b;
    let q=&mut *r;
    drop((p,q));
}
fn keep(mut a:String,mut b:String) {
    let mut r=&mut a;
    let p=&mut *r;
    r=&mut b;
    r.clear();
    drop(p);
}
fn shared(mut a:String,mut b:String) {
    let mut r=&mut a;
    let p=&*r;
    r=&mut b;
    r.clear();
    drop(p);
}
fn same(mut a:String,mut b:String) {
    let mut r=&mut a;
    let p=&mut *r;
    p.clear();
    r=&mut b;
    r.clear();
}
fn untouched(mut a:String) {
    let r=&mut a;
    let p=&mut *r;
    p.clear();
    r.clear();
}
fn one(mut a:String,mut b:String){
    let mut r=&mut a;
    let p=&mut *r; p.clear(); r=&mut b; r.clear();
}
