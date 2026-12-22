fn main() {
    let pair = (String::from("key"), String::from("value"));
    let (key, _) = pair;
    println!("{key}");
    println!("{}", pair.1);
    let point = (3, String::from("p"));
    let (x, ref label) = point;
    println!("{x} {label}");
    let (_, label) = point;
    println!("{label}");
}
