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

// The empty arm still contributes its own state at the join.
// Inside it t.a owns a String. After it "t.a may have moved on L6".
