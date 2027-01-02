#![allow(unused)]

fn read(n: &i32) {}

fn first_score(today: Vec<i32>) -> i32 {
    today[{ 0 }]
}

fn copy_a_score(mut today: Vec<i32>, mut tomorrow: Vec<i32>) {
    let mut page = &mut today;
    let score = page[{ page = &mut tomorrow; 0 }];
    page.push(score);
}

fn borrow_a_score(mut today: Vec<i32>, mut tomorrow: Vec<i32>) {
    let mut page = &mut today;
    let score = &page[{ page = &mut tomorrow; 0 }];
    page.push(1);
    read(score);
}

fn next_list(ready: bool, mut today: Vec<i32>, mut tomorrow: Vec<i32>) {
    let mut page = &mut today;
    let score = page[{
        if ready {
            page = &mut tomorrow;
        }
        0
    }];
    page.push(score);
}
