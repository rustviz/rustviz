fn place(root: Option<i32>, key: String) -> usize {
    match root {
        Some(n) if key.len() == n as usize => 1,
        Some(_) => key.len() + 2,
        None => 3,
    }
}
fn main() {
    println!("{}", place(None, String::new()));
}
