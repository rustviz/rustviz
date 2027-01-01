#![allow(unused)]
fn add_three(points: Vec<i32>) -> i32 {
    points[0] + points[1] + points[2]
}

fn add_and_change(mut points: Vec<i32>) -> i32 {
    points[0] + {
        points.push(3);
        points[1]
    }
}

fn check_entry(flags: Vec<bool>, ready: bool) -> bool {
    flags[0] && (ready || flags[1])
}

fn as_a_value(flags: Vec<bool>, ready: bool) -> bool {
    ready && flags[0]
}

fn print_points(points: Vec<i32>) {
    println!("{}", points[0] + 1);
}

fn as_an_input(points: Vec<i32>, more: bool) {
    let one = Some(points[0]);
    if more {
        println!("{one:?}");
    }
}

fn choose_a_page(ready: bool, pages: Vec<usize>) -> usize {
    if ready {
        pages[0]
    } else {
        pages[1]
    }
}
