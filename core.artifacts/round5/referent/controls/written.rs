struct Hold<'a> { target:&'a mut String }
fn reference(mut a:String,mut b:String){
    let mut h=Hold{target:&mut a};
    let p=&mut *h.target;
    h.target=&mut b;
    drop(p);
}
fn tuple(mut a:String,mut b:String){
    let mut pair=(&mut a,0);
    let p=&mut *pair.0;
    pair.0=&mut b;
    drop(p);
}
fn sibling(mut a:String,mut b:String){
    let mut pair=(&mut a,0);
    let p=&mut *pair.0;
    pair.1=1;
    p.clear();
    pair.0=&mut b;
}
fn arm(mut a:String,mut b:String,yes:bool){
    let mut r=&mut a;
    let p=&mut *r;
    if yes { r=&mut b; r.clear(); }
    drop(p);
}
fn next(s:&mut String)->&mut String { s }
fn result(mut a:String,mut b:String){
    let mut r=&mut a;
    let p=&mut *r;
    r=next(&mut b);
    drop(p);
}
