struct Pair { a: String, b: String }
fn sink(_s: String) {}
pub fn run(mut s: String, flag: bool) -> Option<String> {
    let mut t = Box::new(Pair { a: String::from("go"), b: String::from("b") });
    if flag {
        sink((*t).a);
    } else {
    }
    Some(String::from("end"))
}
fn main() {}
