struct Tag(u8);
impl Drop for Tag { fn drop(&mut self) {} }
fn take(flag: bool, tags: (Tag, Tag, Tag)) { drop(tags); }
fn f() {
    take(false, (Tag(3), Tag(1), Tag(2)));
    let b = Box::new((Tag(4), Tag(5)));
    drop(b);
}
