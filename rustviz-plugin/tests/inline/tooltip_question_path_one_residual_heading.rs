fn run(tp: (String, i32), o: Option<String>) -> Option<usize> {
    match tp {
        (x, 1) => {
            let s = o?;
        }
        (x2, _) => {}
    }
    Some(0)
}
fn main() {}
