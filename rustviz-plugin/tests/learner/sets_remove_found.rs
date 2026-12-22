use std::collections::HashSet;

fn main() {
    let mut open: HashSet<String> = HashSet::from([String::from("door"), String::from("gate")]);
    let first = open.iter().next().cloned();
    if let Some(name) = first {
        open.remove(&name);
        println!("closed {name}");
    }
    println!("{}", open.len());
}
