fn main() {
    let unit = String::from("kg");
    let label = |n: i32| format!("{n} {unit}");
    let unit = 5;
    println!("{}", label(unit));
    let label = label(unit * 2);
    println!("{label}");
    let unit = label.len();
    println!("{unit}");
}
