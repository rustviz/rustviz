struct Pair {
    a: String,
    b: String,
}

fn id<T>(t: T) -> T {
    t
}

fn maybe(s: String) -> Option<String> {
    Some(s)
}

fn main() {
    let s = String::from("abc");
    let o = maybe(id(s));
    loop {
        let s2 = String::from("hi");
        if o.is_some() {
            let p = Pair { a: String::from("rust"), b: s2 };
            return;
        }
        break;
    }
}
