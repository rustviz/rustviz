fn main() {
    let mut count = 0;
    let mut add = |n: i32| {
        if n < 0 {
            return;
        }
        count += n;
    };
    add(3);
    add(-1);
    println!("{count}");
    count += 1;
    println!("{count}");
}
