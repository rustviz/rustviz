#![allow(unused)]

fn name_a_seat(mut points: Vec<usize>) -> usize {
    let first = points[{
        let seat = 0;
        seat
    }];
    points.push(3);
    first
}

fn two_seats(mut points: Vec<usize>) -> usize {
    points[{
        let seat = 0;
        seat
    }] + {
        points.push(3);
        points[1]
    }
}

fn book_a_seat(mut flags: Vec<bool>, open: bool) -> bool {
    open && flags[{
        let seat = 0;
        seat
    }] && {
        flags.push(true);
        true
    }
}

fn use_the_key(points: Vec<usize>) -> usize {
    points[points.len() - 1]
}
