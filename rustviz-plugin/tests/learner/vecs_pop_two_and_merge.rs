fn main() {
    let mut parts = vec![String::from("c"), String::from("b"), String::from("a")];
    while let Some(mut first) = parts.pop() {
        let Some(second) = parts.pop() else {
            println!("result: {first}");
            break;
        };
        first.push_str(&second);
        parts.push(first);
    }
    println!("{}", parts.is_empty());
}
