fn g(s: String) -> String {
    let mut i = 0;
    loop {
        i += 1;
        if i == 2 {
            return s;
        }
    }
}
fn main() { g(String::new()); }
