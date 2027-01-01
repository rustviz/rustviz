fn show(page: &i32) {}

fn read_a_different_page(again: bool, choose: bool, mut x: i32, y: i32, z: i32) {
    let mut p = &z;
    let mut r = &y;
    while again {
        if choose {
            p = r;
        } else {
            r = &x;
            r = &y;
            x = 1;
        }
    }
}

fn stop_before_the_test(again: bool, choose: bool, mut x: i32, y: i32, z: i32) {
    let mut p = &z;
    let mut r = &y;
    while again {
        if choose {
            p = r;
        } else {
            r = &x;
            r = &y;
            x = 1;
            p = &z;
        }
    }
}

fn read_after_a_choice(again: bool, choose: bool, mut x: i32, y: i32, z: i32) {
    let mut p = &z;
    let mut r = &y;
    while again {
        r = &x;
        r = &y;
        if choose {
            x = 1;
        } else {
            p = r;
        }
    }
}

fn replace_before_the_write(again: bool, choose: bool, mut x: i32, y: i32, z: i32) {
    let mut p = &z;
    let mut r = &y;
    while again {
        if choose {
            p = r;
        } else {
            r = &x;
            p = &z;
            r = &y;
            x = 1;
        }
    }
}
