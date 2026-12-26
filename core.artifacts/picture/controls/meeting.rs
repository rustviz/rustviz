// The alternatives have to reach their own actions before joining.
enum Either { Left(u32), Right(u32) }
fn read(e: Either) -> u32 {
    match e {
        Either::Left(x) | Either::Right(x) => {
            x
        }
    }
}

enum Tuple { A(i32, i32), B(i32, i32) }
fn with_extra(t: Tuple) -> i32 {
    match t {
        Tuple::A(n, _) | Tuple::B(_, n) => {
            n + 1
        }
    }
}
