fn unless_empty(items: &[String], then: impl FnOnce(&String) -> usize) -> usize {
    if items.is_empty() {
        return 0;
    }
    then(&items[0])
}

fn main() {
    let extra = String::from("??");
    let names = vec![String::from("Mia")];
    let size = unless_empty(&names, |first| first.len() + extra.len());
    let none = unless_empty(&[], |_| {
        drop(extra);
        1
    });
    println!("{size} {none} {}", names.len());
}
