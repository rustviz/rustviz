fn move_then_refill(mut s:String) {
    drop(s); s=String::new(); drop(s);
}
fn copy(mut x:i32) {
    x = x + 1;
}
fn swap(mut a:String, mut b:String) {
    (a, b) = (b, a);
}
fn swap_refs(mut a:&'static mut String, mut b:&'static mut String) {
    (a, b) = (b, a);
}
fn indexed(mut values:Vec<String>, s:String) {
    values[0] = s;
}
fn replace(mut s:String) {
    s = s.clone();
}
