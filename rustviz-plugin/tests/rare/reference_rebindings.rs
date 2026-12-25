fn reused(mut a: String,b: String) {
    let mut r = &a;
    let _ = r.len();
    let _still_here = a.len();
    r = &b;
    let _ = r.len();
}
fn fresh(mut a: String,mut b: String) {
    let mut r = &mut a;
    r.push('a');
    let _free = a.len();
    r = &mut b;
    r.push('b');
}
fn live(mut a: String,mut b: String) {
    let mut r = &mut a;
    let v = &mut *r;
    v.push('a');
    let _free = a.len();
    r = &mut b;
    r.push('b');
}
fn alternatives(mut a:String,b:String,p:bool) {
    let mut r = &a;
    if p {
        let _free = a.len();
        r=&b;
    }
    let _ = r.len();
}
fn within(mut a:String,b:String,p:bool) {
    let mut r = &a;
    if p {
        r=&b;
    }
    let _ = r.len();
}
struct Hold<'a> { r:&'a String, n:usize }
fn member(mut a:String,b:String) {
    let mut h = Hold{r:&a,n:0};
    let _ = h.r.len();
    h.n += 1;
    h.r = &b;
    let _ = h.r.len();
}
fn never_read(mut a: String,b: String) {
    let mut r=&a;
    let _free = a.len();
    r=&b;
    let _=r.len();
}
fn main() {}

struct Pair<'a> { r:&'a String, other:String }
fn sibling(mut a:String) {
    let h = Pair { r:&a, other:String::new() };
    let _ = (h.r.len(), h.other.len());
    let _ = a.len();
}
struct Kept<'a> { r:&'a String, other:String }
impl Drop for Kept<'_> {
    fn drop(&mut self) { let _ = self.r.len(); }
}
fn used_in_drop(mut a:String) {
    let h = Kept { r:&a, other:String::new() };
    let _ = (h.r.len(), h.other.len());
    let _ = a.len();
}
fn after_copy(mut a:String) {
    let h = Pair { r:&a, other:String::new() };
    let x = h.r;
    let _ = x.len();
    let _ = a.len();
}
