fn main() {
    let source = String::from("visible");
    let concealed = source; // rustviz: skip
    let dest = concealed;
    let opt = String::from("absent"); // rustviz: skip
    let r = &opt;
    println!("{r} {dest}");
    let secret = String::from("hidden"); // rustviz: skip
    let holder = Some(&secret);
    drop(holder);
}
