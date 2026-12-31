#![allow(unused)]

fn copy(r: &i32) -> i32 {
    return *r
}

fn update(r: &mut i32) {
    return *r += 1

}

fn grouped(r: &mut i32) {
    (
        return *r += 1
    )
}

fn statement(r: &mut i32) {
    return *r += 1;
}

fn literal() -> i32 {
    return -((3))
}

fn pass(r: &i32) -> i32 {
    return copy(r)
}

fn move_out(x: String) -> Option<String> {
    return Some(x)
}

fn print(n: i32) {
    return println!("{n}")
}

fn via_block(r: &mut i32) {
    return {
        *r = 3
    }
}
