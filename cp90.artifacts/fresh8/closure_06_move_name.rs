fn call_twice<F: Fn()>(action: F) {
    action();
    action();
}

fn main() {
    let name = String::from("Ada");
    let greeting = String::from("Good morning");

    let greet = || println!("{}, {}!", greeting, name);
    call_twice(greet);
    println!("still have {}", greeting);

    let farewell = move || println!("Goodbye, {}!", name);
    farewell();
    call_twice(farewell);

    println!("{} was only borrowed", greeting);
}
