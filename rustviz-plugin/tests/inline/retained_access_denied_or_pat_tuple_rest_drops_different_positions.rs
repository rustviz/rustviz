// combo: or_pat + custom_drop + rest_pat: an or-pattern picking the first or last element of a 3-tuple of Drop values leaves different elements to drop per branch
struct Tag(u8);
impl Drop for Tag {
    fn drop(&mut self) {}
}

fn pick_tag(flag: bool, tup: (Tag, Tag, Tag)) -> Tag {
    match (flag, tup) {
        (true, (t, ..)) | (false, (.., t)) => t,
    }
}

fn main() {
    let _ = pick_tag(true, (Tag(1), Tag(2), Tag(3)));
}
