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

fn len_of(s: &String) -> usize {
    s.len()
}

fn main() {
    let p = Pair { a: String::from("x"), b: String::from("hi") };
    let h = Holder { r: p.get_a(), n: 1 };
    if true {
        let s5 = 'blk: {
            break 'blk p.b;
        };
    } else {
        len_of(h.r);
    }
}
