fn even(n: i32) -> bool {
    n % 2 == 0
}

fn half(count: Option<i32>) -> i32 {
    match count {
        Some(n) if even(n) => n / 2,
        _ => 0,
    }
}

fn main() {
    println!("{}", half(Some(4)));
}
