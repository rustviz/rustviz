struct Pair { left: String, right: String }

fn release_fields() {
    let pair = Pair { left: String::from("left"), right: String::from("right") };
    let first = &pair.left;
    let second = &pair.right;
    println!("{first} {second}");
    drop(pair);
}

fn release_through_slot() {
    let value = String::from("value");
    let slots = (&value,);
    let child = &*slots.0;
    println!("{child}");
    drop(value);
}

fn local_called_caller() {
    let caller = String::from("local");
    let holder = &caller;
    println!("{holder}");
    drop(caller);
}

fn main() {
    release_fields();
    release_through_slot();
    local_called_caller();
}
