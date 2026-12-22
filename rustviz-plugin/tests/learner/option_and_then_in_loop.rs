fn half(n: i32) -> Option<i32> {
    if n % 2 == 0 { Some(n / 2) } else { None }
}

fn main() {
    let inputs = vec![Some(8), None, Some(3)];
    for input in &inputs {
        let result = input.and_then(half);
        if result.is_none() {
            println!("skipping {input:?}");
            continue;
        }
        println!("{result:?}");
    }
    println!("{}", inputs.len());
}
