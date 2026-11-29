struct Pair { left: String, right: String }

impl Pair {
    fn reset(&mut self) { self.right.clear(); }
}

fn update(flag: bool) -> String {
    let mut p = Pair { left: String::from("left"), right: String::from("right") };
    if flag { p.reset(); } else { p.right = String::from("replacement"); }
    p.right
}

fn main() {
    assert_eq!(update(true), "");
    assert_eq!(update(false), "replacement");
}
