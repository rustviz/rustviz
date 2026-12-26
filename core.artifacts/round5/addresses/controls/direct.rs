fn inferred<'a>(mut y:&'a String,z:&'a String) {
    let h=&y;
    drop(h);
    y=z;
    drop(y);
}
fn coercion<'a>(mut y:&'a String,z:&'a String) {
    let h:&String=&y;
    y=z;
    drop(h);
}
fn direct<'a>(mut y:&'a String,z:&'a String) {
    let h=&*y;
    y=z;
    drop(h);
}
fn field<'a>(mut y:(&'a String, i32),z:&'a String) {
    let h:&String=&y.0;
    y.0=z;
    drop(h);
}
fn slot<'a>(mut y:[&'a String;1],z:&'a String) {
    let h:&String=&y[0];
    y[0]=z;
    drop(h);
}
fn rm(mut x:&mut String) {
    let h:&mut String=&mut x;
    h.clear();
    x.clear();
}
fn choice<'a>(c:bool,x:&'a String,y:&'a String) {
    let h:&String=if c { &x } else { &y };
    drop(h);
}
fn take<'a>(y:&'a String) -> &'a String {
    &y
}
fn many<'a>(z:&'a String) -> &'a String {
    &&z
}
