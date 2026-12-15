struct Part {
    text: String,
}
struct Whole {
    part: Part,
    count: u32,
}
fn main() {
    let mut obj = Whole {
        part: Part {
            text: String::from("first"),
        },
        count: 0,
    };
    let parent = &mut obj;
    let inner = &mut parent.part;
    let leaf: &mut String = &mut inner.text;
    parent.count = 1;
    *leaf = String::from("last");
    assert_eq!(obj.part.text, "last");
    assert_eq!(obj.count, 1);
    let mut i = 255;
    let p = &mut i;
    *p = 255;
    assert_eq!(i, 255);
}
