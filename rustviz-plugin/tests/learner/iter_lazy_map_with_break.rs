fn main() {
    let numbers = vec![1, 2, 3, 4];
    let mut calls = 0;
    let doubled = numbers.iter().map(|n| {
        calls += 1;
        n * 2
    });
    for value in doubled {
        if value > 4 {
            println!("stop at {value}");
            break;
        }
    }
    println!("{calls} calls for {} numbers", numbers.len());
}
