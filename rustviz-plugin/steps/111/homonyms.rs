#![allow(unused)]
fn example_helper() {} // rustviz: hide

fn f() {
    {fn g(x: bool){if x {loop{break}}}}
    {fn g(mut x: i32){x={1}}}
}
fn same() {
    {fn g(λ:bool){if λ {loop{break}}}} {fn g(mut x:i32){x={0}}}
}
fn either() {
    {fn g(x:i32)->i32{x}}
    {fn g(x:bool){if x {loop{break}}}}
}
fn masked() {
    {fn g(x:i32){} } // rustviz: skip
    {fn g(x:bool){if x {loop{break}}}}
}
