fn main() {
    let mut n = 0;
    let mut add = |k: i32| n += k;
    add(1);
    add(2);
    println!("{n}");
    n = 10;
    println!("{n}");
}
