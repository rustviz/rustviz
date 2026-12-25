struct Parcel { inner: Box<String>, note: String }
struct Flag;
impl Drop for Flag { fn drop(&mut self) {} }
fn empty(mut b: Box<String>, new: Box<String>) {
    let previous = *b;
    /* empty */
    b = new;
    /* now */
}
fn sometimes(mut b: Box<String>, take: bool) {
    if take {
        drop(*b);
        /* gone */
    } else {
        /* kept */
    }
    /* join */
    b = Box::new(String::new());
    /* again */
}
fn refilled(mut b: Box<String>, new: Box<String>) {
    drop(*b);
    *b = String::new();
    /* refilled */
    b = new;
}
fn in_place(mut b: Box<String>, new: String) {
    drop(*b);
    /* in_place */
    *b = new;
}
fn layer(mut b: Box<Box<String>>, new: Box<Box<String>>, take: bool) {
    if take { drop(**b); }
    /* twice */
    b = new;
}
fn nested(mut v: Parcel, new: Box<String>) {
    let moved = *v.inner;
    /* record */
    v.inner = new;
    /* now_inner */
}
fn late(mut b: Box<Flag>, take: bool, mut replacement: Option<Box<Flag>>) -> Option<()> {
    if take { drop(*b); }
    /* late */
    b = replacement.take()?;
    /* done */
    Some(())
}
fn copy(mut b: Box<(i32, i32)>, new: Box<(i32, i32)>) {
    let old = *b;
    /* copy */
    b = new;
}
fn store(mut v: Parcel, new: Parcel) {
    drop(*v.inner);
    /* outer */
    v = new;
}
fn branches(mut b: Box<String>, take: bool, c: bool, new: Box<String>) {
    if take { drop(*b); }
    if c {
        /* choice */
        b = new;
    }
}
fn refill_one(mut b: Box<String>, c: bool, new: Box<String>) {
    drop(*b);
    if c { *b = String::new(); }
    /* sometimes */
    b = new;
}
