struct Pair { name: String, tag: String }
struct Wrapper { inner: Box<String>, other: String }
struct Record { name: String, n: i32 }

fn keep(_: String) {}

fn sibling() {
    let b = Box::new(Pair { name: String::new(), tag: String::new() });
    keep(b.name);
    let n = b.tag.len();
}

fn all_fields() {
    let b = Box::new(Pair { name: String::new(), tag: String::new() });
    let Pair { name, tag } = *b;
    keep(tag);
    keep(name);
}

fn conditional_member(flag: bool) {
    let b = Box::new(Pair { name: String::new(), tag: String::new() });
    if flag { keep(b.name); }
    let n = b.tag.len();
}

fn sole_field() {
    let b = Box::new(Record { name: String::new(), n: 1 });
    keep(b.name);
    let n = b.n;
}

fn through_member() {
    let w = Wrapper { inner: Box::new(String::new()), other: String::new() };
    let value = *w.inner;
    keep(value);
    let n = w.other.len();
}

fn through_one_way(flag: bool) {
    let w = Wrapper { inner: Box::new(String::new()), other: String::new() };
    if flag { keep(*w.inner); }
    let n = w.other.len();
}

fn twice() {
    let b = Box::new(Box::new(String::new()));
    keep(**b);
}
