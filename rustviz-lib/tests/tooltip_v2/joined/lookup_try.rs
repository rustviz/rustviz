use std::collections::HashMap;
fn bump(m: &mut HashMap<String, i32>, on: bool) -> Option<usize> {
    let r = if on { m.get_mut("a") } else { None };
    let n = r?;
    *n += 1;
    Some(m.len())
}
fn main() {
    let mut m = HashMap::from([(String::from("a"), 1)]);
    println!("{:?}", bump(&mut m, true));
}
