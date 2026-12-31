#![allow(unused)]

type T<const N:usize> = i32;
fn top(x:i32) {
    let a:T<{
        fn other(x:i32) -> i32 {
            x
        }
        1
    }> = x;
}

type S<const N:usize> = String;
fn block_in_path() -> String {
    S::<{
        fn inside(y:bool) -> bool { y }
        1
    }>::from("word")
}
