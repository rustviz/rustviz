fn operation(symbol: char) -> Option<Box<dyn Fn(i32, i32) -> i32>> {
    match symbol {
        '+' => Some(Box::new(|a, b| a + b)),
        '-' => Some(Box::new(|a, b| a - b)),
        _ => None,
    }
}

fn main() {
    let symbols = ['+', '?', '-'];
    for symbol in symbols {
        let Some(op) = operation(symbol) else {
            println!("skip {symbol}");
            continue;
        };
        println!("{}", op(6, 4));
    }
    println!("{}", symbols.len());
}
