struct Tag(u8);
impl Drop for Tag { fn drop(&mut self) {} }
fn take(flag: bool, tags: (Tag, Tag, Tag)) -> usize { drop(tags); flag as usize }
fn f() {
    let total = take(false, (Tag(3), Tag(1), Tag(2)));
    drop(total);
}
