fn main() {
    let mut stack = vec![String::from("c"), String::from("stop"), String::from("a")];
    let mut out = String::new();
    while let Some(top) = stack.pop()
        && top != "stop"
    {
        out.push_str(&top);
    }
    println!("{out} left {}", stack.len());
}
