fn receive(mut a:String,b:String,c:bool) {
    a=if c {a} else {b};
    drop(a);
}
fn twice(mut a:String,b:String,c:bool) {
    a=if c {a} else {b}; a=if c {a} else {String::new()};
    drop(a);
}
fn explicit(mut p:(String,String),b:String,c:bool) {
    p.0=if c {p.0} else {b};
    drop(p);
}
fn split(mut a:String,b:String,c:bool) {
    a=if c {
        a
    } else {
        b
    };
    drop(a);
}
fn two(mut a:String,c:bool) {
    a=if c {a} else {a};
    drop(a);
}
fn copy(mut a:u8,c:bool) {
    a=if c {a} else {0};
    let x=a;
}
fn hidden(mut a:String,n:u8,c:bool) {
    a=match n {0 if c=>a,1=>a,_=>String::new()};
    drop(a);
}
