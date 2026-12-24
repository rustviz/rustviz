// A type defined inside a closure has a compiler path with an
// anonymous component. "v holds a Tag." Its source name is Tag.
fn main() {
    let build = || {
        struct Tag;
        let v = Tag;
        v
    };
    let _ = build();
}
