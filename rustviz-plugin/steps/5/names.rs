#![allow(unused, non_snake_case, mixed_script_confusables)]

fn f(א: ()) { let ב = א; }
fn אב(גד: i32) { let הו = גד; }
fn wide(WWWWWWWW: (), WWWWWWWm: ()) {}

fn literal() -> i32 { -1 }
fn grouped() -> i32 { (
    - /* keep the first row */
    (12)
) }

fn raw(r#אב: i32) { let r#גד = r#אב; }
