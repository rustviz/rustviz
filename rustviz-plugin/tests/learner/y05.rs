use std::collections::HashMap;
fn main() {
    let mut m = HashMap::from([(1, String::from("a"))]);
    let quiet = m.len() > 3;
    let found = if quiet {
        None
    } else {
        m.get_mut(&1)
    };
    if let Some(s) = found {
        s.push('!');
    }
    println!("{}", m.len());
}
