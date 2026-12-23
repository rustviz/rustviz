fn check(n: i32, msg: &String) {
    if n < 0 {
        panic!("negative: {}", msg);
    }
}
fn main() {
    let m = String::from("m");
    check(1, &m);
    let x = m;
    println!("{}", x);
}
