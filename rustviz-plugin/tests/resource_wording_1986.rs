use std::hint::black_box;

struct References<'a> {
    text: &'a String,
}

fn inspect<T>(value: &T) {
    black_box(value);
}

fn take<T>(value: T) {
    black_box(&value);
}

fn struct_borrow() {
    let text = String::from("text");
    let mut refs = References { text: &text };
    let another = References { text: &text };
    let aliases = [&refs, &another];
    let refs_view = aliases[0];
    black_box(refs_view.text);
    refs = References { text: &text };
    take(refs);
}

fn tuple_borrow() {
    let mut text = String::from("text");
    let tuple = (&mut text,);
    let tuple_view = &tuple;
    inspect(tuple_view);
    let pair = tuple;
    take(pair);
}

fn array_borrow(array: [&mut String; 1]) {
    let array_view = &array;
    inspect(array_view);
}

fn option_borrow() {
    let mut last = String::from("last");
    let option = Some(&mut last);
    inspect(&option);
    let strings = vec![String::from("positive control")];
    inspect(&strings);
}

fn consume<T>(captured: T) {
    let f = move || drop(captured);
    f();
}

fn replace<T>(slot: &mut T, next: T) {
    *slot = next;
}

fn replace_bound<T: Drop>(slot: &mut T, next: T) {
    *slot = next;
}

fn replace_local<T>(mut previous: T, next: T) {
    black_box(&previous);
    previous = next;
    black_box(&previous);
}

fn identity<T>(value: T) -> T {
    value
}

fn borrow_temporary<T>(value: T) {
    let borrowed = &identity(value);
    black_box(borrowed);
}

fn take_string() {
    take(String::from("generic drop"));
}
