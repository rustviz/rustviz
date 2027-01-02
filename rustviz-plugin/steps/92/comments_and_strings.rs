const SAMPLE: &str = r#"
    // fn lend() {} // rustviz: hide
"#;
/*
    // use shelf::lend;
    // the note ends here */
 // About the helper.
 //// This too.
fn lend() -> i32 { 7 } // rustviz: hide

fn copy() {
    let x = lend();
    let y = x;
}
