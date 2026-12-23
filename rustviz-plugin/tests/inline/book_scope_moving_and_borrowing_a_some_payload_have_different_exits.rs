fn consume(record: Option<String>) -> String {
    let Some(name) = record else {
        return String::new();
    };
    name
}
fn inspect(input: Option<String>) -> usize {
    let Some(ref borrowed) = input else {
        return 0;
    };
    borrowed.len()
}
fn main() {
    let a = consume(Some(String::from("Kay")));
    println!("{}", inspect(Some(a)));
}
