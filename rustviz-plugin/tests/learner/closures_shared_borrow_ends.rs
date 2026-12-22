fn main() {
    let mut names = vec![String::from("Ann")];
    let has = |name: &str| names.iter().any(|n| n == name);
    let ann = has("Ann");
    let bob = has("Bob");
    if ann && !bob {
        names.push(String::from("Bob"));
    }
    let show = || println!("{:?}", names);
    show();
    show();
    names.clear();
}
