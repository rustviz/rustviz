use std::collections::HashMap;
fn main() {
    let mut m = HashMap::from([("a", 1)]);
    let on = m.len() == 1;
    let r = if on { m.get_mut("a") } else { None };
    let Some(n) = r else {
        println!("{}", m.len());
        return;
    };
    *n += 1;
    println!("{}", m.len());
}
