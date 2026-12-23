fn main() {
    let a: i32 = 3;
    let price = if a == 1 {
        a.pow(2)
    } else if a == 2 {
        a.pow(3)
    } else if a == 3 {
        a.pow(4)
    } else if a == 4 {
        a.pow(5)
    } else {
        a.pow(6)
    };
    println!("{price}");
}
