fn main() {
    let n = 30;
    let six = n % 6 == 0;
    let five = n % 5 == 0;

    if six && five {
        println!("{n} is a multiple of both.");
    } else if six || five {
        println!("{n} is a multiple of one.");
    } else {
        println!("{n} is a multiple of neither.");
    }
}
