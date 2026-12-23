fn main() {
    let spaces = "   ";
    let spaces = spaces.len();
    let mut stack = vec![String::from("a"), String::from("b")];
    while let Some(top) = stack.pop() {
        println!("{top}");
    }
    let mut counter = 0;
    let result = loop {
        counter += 1;
        if counter == 10 {
            break counter * 2;
        }
    };
    println!("{spaces} {result}");
}
