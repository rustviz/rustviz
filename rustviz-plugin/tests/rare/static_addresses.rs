// Each access uses a different compiler address. Both read one COUNT.
// "COUNT holds an i32." No pointer is acquired or dropped by COUNT.
static COUNT: i32 = 2;

fn main() {
    let a = COUNT;
    let b = &COUNT;
    let _ = a + b;
}
