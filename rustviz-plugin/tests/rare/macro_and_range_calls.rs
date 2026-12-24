macro_rules! extract { ($value:expr) => { $value? }; }

fn take(limit: i32, data: Option<String>) -> Option<usize> {
    let s = extract!(data);
    let range = 2..=limit;
    Some(s.len() + range.count())
}
fn main() {}
