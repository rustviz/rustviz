// The variable `val` belongs to the macro, so it gets no column.
macro_rules! show {
    ($e:expr) => {{
        let val = $e;
        println!("{val}");
    }};
}

fn main() {
    let a = 1;
    show!(a + 2);
}
