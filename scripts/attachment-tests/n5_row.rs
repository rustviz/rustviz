fn f(s: String) -> String {
    let mut i = 0;
    while i < 10 {
        if i == 2 { return s; }
        i += 1;
    }
    s
}
fn main() { f(String::new()); }
