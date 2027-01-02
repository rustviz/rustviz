fn read_seven(a: &i32, b: &i32, c: &i32, d: &i32, e: &i32, f: &i32, g: &i32) {}

fn remember_addresses(c: bool, b: bool, x: i32, y: i32) {
    let mut first = &x;
    let mut second = &x;
    let mut third = &x;
    let mut fourth = &x;
    let mut fifth = &x;
    let mut sixth = &x;
    let mut seventh = &x;
    while c {
        seventh = sixth;
        sixth = fifth;
        fifth = fourth;
        fourth = third;
        third = second;
        second = first;
        first = if b { &x } else { &y };
    }
    read_seven(first, second, third, fourth, fifth, sixth, seventh);
}
