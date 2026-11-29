fn observe<T>(_: &T) {}

fn generic<T>(mut item: T) -> T {
    let borrowed = &mut item;
    observe(borrowed);
    item
}

fn copy_bound<T: Copy>(mut count: T) -> T {
    let read = &mut count;
    observe(read);
    count
}

fn boxed_value(mut boxed: Box<i32>) {
    let inner = &mut *boxed;
    observe(inner);
    *boxed += 1;
}
