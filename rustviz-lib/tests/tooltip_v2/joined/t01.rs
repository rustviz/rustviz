use std::collections::HashMap;
fn main() {
    let mut m: HashMap<u32, String> = HashMap::new();
    m.insert(1, String::from("a"));
    let k = m.len() == 1;
    let r = if k { m.get_mut(&1) } else { None };
    println!("mid");
    println!("mid2");
    if let Some(x) = r { x.push('b'); }
    println!("{:?}", m);
}
