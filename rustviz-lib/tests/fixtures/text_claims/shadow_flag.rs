fn shadow_flag(flag: bool, other: bool, s: &mut String) -> bool {
    let m = &mut *s;
    let was = flag;
    let flag = other;
    if flag {
        println!("{}", s);
        return was;
    }
    m.push('a');
    was
}

fn main() {
    let mut s = String::from("read_after_dot");
    assert!(!shadow_flag(false, true, &mut s));
}
