fn main() {
    let value = String::from("value");
    let slots = (&value, &value);
    let child = &*slots.0;
    println!("{child}");
    drop(value);
}
