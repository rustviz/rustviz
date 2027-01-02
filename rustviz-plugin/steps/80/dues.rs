#![allow(unused)]

fn add_fee(mut total: i32, member: bool) -> i32 {
    total += if member { 5 } else { 8 };
    total
}
