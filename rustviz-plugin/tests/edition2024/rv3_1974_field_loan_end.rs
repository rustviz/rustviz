struct Holder<'a> {
    r: &'a String,
    n: i32,
}

struct Pair {
    a: String,
    b: String,
}

impl Pair {
    fn get_a(&self) -> &String {
        &self.a
    }
}

fn make() -> String {
    String::from("made")
}

fn id<T>(t: T) -> T {
    t
}

fn holder<'a>(s: &'a String) -> Holder<'a> {
    Holder { r: s, n: 0 }
}

fn main() {
    let s = String::from("hey");
    let s2 = String::from("hi");
    let mut h = holder(&s2);
    let s3 = if s2.len() > 1 {
        id(s)
    } else {
        make()
    };
    let p = Pair { a: String::from("hey"), b: String::from("hey") };
    if s3.len() > 1 {
        if s2.len() > 1 {
            println!("{s2}");
        }
    } else {
        h.r = p.get_a();
    }
}
