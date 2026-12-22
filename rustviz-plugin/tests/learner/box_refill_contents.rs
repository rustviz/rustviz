fn main() {
    let mut slot = Box::new(String::from("old"));
    let contents = *slot;
    println!("{}", contents);
    if contents.is_empty() {
        return;
    }
    *slot = String::from("new");
    slot.push('!');
    println!("{}", slot);
}
