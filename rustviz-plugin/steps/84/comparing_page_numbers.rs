#![allow(unused)]

fn smaller(x: &i32) -> bool {
    x < &5
}

fn larger(x: &i32) -> bool {
    &(1 + 2) > x
}

fn limit(x: &i32) -> bool {
    x > &(2 + 3)
}

fn constants() -> bool {
    &(2 + 1) < &(2 + 2)
}

fn choice(a: bool, x: &i32) -> bool {
    a && x > &0
}

fn always(x: &bool) -> bool {
    &(3 > 4) <= x
}

fn no(x: &bool) -> bool {
    x == &false
}

fn same(x: &i32) -> &i32 {
    x
}

fn compare(x: &i32) -> bool {
    same(x) < &5
}

fn again(x: &i32) -> bool {
    &8 < same(x)
}

fn update(x: &mut i32) {
    *x += 1;
}

fn test() {
    update(&mut (2 + 3));
}

fn use_two(z: &i32) {}

fn changed() {
    use_two(&mut (1 + 2));
}

fn a_pair_of_pages(x: &(i32, i32)) -> bool {
    x == &(3, 1)
}

fn last_digit(x: &char) -> bool {
    x <= &'9'
}

fn new_line(x: &char) -> bool {
    &'\n' == x
}

fn add(x: i32) -> i32 {
    x + 5
}

fn check_a_number(x: i32) -> bool {
    &add(x) > &(4 + 5)
}

fn another(x: &i32) -> bool {
    x != &(-3)
}

fn an_answer(x: &bool) -> bool {
    x == &(!true)
}

fn a_limit(x: &i32) -> bool {
    x < &((1 + 2) * 3)
}

fn rate(x: &f64) -> bool {
    x <= &(3.5 * 7.0)
}

fn find_first_page(x: &i32) {
    let v = vec![x];
    let _ok = v.contains(&&1);
}

fn borrowed_sums(x: &i32, y: i32) {
    let v = vec![x];
    let _ok = v.contains(&&(y + 1));
}

fn main() {}
