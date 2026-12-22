fn main() {
    let mut stack = vec![String::from("a"), String::from("b")];
    loop {
        let Some(top) = stack.pop() else {
            break;
        };
        println!("{top}");
    }
    println!("{}", stack.len());
}
