#![allow(unused)]

fn show(n: &i32) {
    println!("{n}");
}

fn compare(first: &i32, second: i32) -> bool {
    *first > second
}

fn add(x: i32) -> i32 {
    x + 1
}

fn total(mut x: i32) {
    show(&(x + 1));
    compare(&(x + 1), {
        x += 2;
        x
    });
}

fn the_product(x: i32, y: i32) {
    show(&(x * y));
}

fn a_sum_over_lines(x: i32, y: i32) {
    show(&(x + y));
}

fn a_negative(x: i32) {
    show(&(-x));
}

fn next_page(x: i32) {
    show(&add(x));
}

fn next_column(x: i32) {
    show(&(add(x) + 1));
}

fn reading_a_page(x: i32, y: i32) -> bool {
    compare(&(x + 1), y)
}

fn more_pages(flag: bool, x: i32) -> bool {
    flag && compare(&(x + 1), x)
}

fn before_the_update(mut x: i32, flag: bool) {
    compare(
        &(x + 1),
        if flag {
            x = 7;
            x
        } else {
            2
        },
    );
}

fn was_empty(name: String) -> bool {
    let lengths = vec![0usize, 2];
    lengths.contains(&name.len())
}

fn selected(mut name: String) -> bool {
    let sizes = vec![0usize, 2];
    let found = sizes.contains(&(name.len() + 1));
    name.clear();
    found
}

fn by_reference(x: &i32) {
    show(&(*x + 1));
}

fn another(x: i32) {
    show(&mut (x + 2));
}

fn plus_one(n: &mut i32) {
    *n += 1;
}

fn adjusting(x: i32) {
    plus_one(&mut (x + 1));
}

fn yes_or_no(t: &bool) {
    println!("{t}");
}

fn decision(x: i32, y: i32) {
    yes_or_no(&(x < y));
}

fn both(x: i32, y: i32) {
    yes_or_no(&(x > 0 && y > 0));
}

fn either(x: &bool, y: i32) -> bool {
    *x && y > 2
}

fn give(x: &i32) -> bool {
    *x > 0
}

fn update(x: &mut i32) {
    *x += 1;
}

fn after_call(mut x: i32) -> bool {
    compare(&add(x + 1), {
        x = 3;
        x
    })
}

fn after_test(mut x: i32) -> bool {
    either(&(x > 0), {
        x = 2;
        x
    })
}

fn before_another_input(mut x: i32) -> bool {
    either(&(x > 1 && x > 2), {
        x += 1;
        x
    })
}

fn before_either(mut x: i32, flag: bool) -> bool {
    either(&(flag || x > 1), {
        x = 2;
        x
    })
}

fn later_change(mut x: i32) -> bool {
    either(&give(&(x + 1)), {
        x = 3;
        x
    })
}

fn twice(mut x: i32) -> bool {
    compare(&(x + x), {
        x = 2;
        x
    })
}

fn onward(mut x: i32) -> bool {
    either(&(x > 0), {
        update(&mut x);
        x
    })
}

fn wait(mut x: i32) -> bool {
    either(
        &(x > 0),
        if x > 1 {
            update(&mut x);
            x
        } else {
            0
        },
    )
}

fn through_p(p: &mut i32) -> bool {
    compare(&(*p + 1), {
        *p += 1;
        *p
    })
}

fn compare_the_sums(x: i32, y: i32) -> bool {
    &(x + 1) == &(y + 1)
}

fn checked_again(x: i32) {
    assert_eq!(give(&(x + 1)), true);
}

fn main() {
    total(4);
}
