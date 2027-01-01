#![allow(unused, unused_parens)]

fn first(flags: Vec<bool>) -> bool {
    flags[0]
}

fn first_seat(open: bool, flags: Vec<bool>, seats: Vec<usize>) -> bool {
    open && flags[seats[0]]
}

fn same_list(open: bool, seats: Vec<usize>) -> bool {
    let last = seats.len() - 1;
    open || seats[seats[last]] == 0
}

fn shared_list(flags: &Vec<bool>, index: usize) -> bool {
    !flags[index] || flags[0]
}

fn set_flag(mut ready: bool, flags: Vec<bool>) -> bool {
    if !ready {
        ready = flags[0];
    }
    ready
}

fn set_first(open: bool, ready: &mut bool, flags: Vec<bool>) {
    if open || flags[1] {
        *ready = flags[0];
    }
}

fn add_points(mut sum: i32, points: Vec<i32>) -> i32 {
    sum += points[0];
    sum
}

fn grouped(flags: Vec<bool>, open: bool) -> bool {
    let first = ((flags[0]));
    first || ((flags[
        1
    ])) && open
}

fn read_and_keep(mut flags: Vec<bool>, open: bool) {
    if open && flags[0] {
        let next = flags[1];
        flags.push(next);
    }
}

fn selected_value(flags: Vec<bool>, open: bool) -> u8 {
    match flags[0] && open {
        true => 10,
        false => 5,
    }
}

fn added(open: bool, points: Vec<i32>) -> i32 {
    if open && points[0] > 0 {
        points[0] + points[1]
    } else {
        0
    }
}

fn closing(flags: Vec<bool>, day: usize, open: bool) -> bool {
    open && flags[day + 1]
}

fn across_lines(flags: Vec<bool>, day: usize, open: bool) -> bool {
    open &&
        flags[
            day
        ]
}

fn add_flag(open: bool, mut flags: Vec<bool>) {
    flags.push(open && flags[0]);
}

fn first_two(points: Vec<i32>) -> Vec<i32> {
    vec![points[0], points[1]]
}

fn enter(flags: Vec<bool>, open: bool) -> Option<bool> {
    Some(open || flags[0])
}
