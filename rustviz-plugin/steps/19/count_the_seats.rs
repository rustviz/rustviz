#![allow(unused, non_local_definitions)]
struct Ticket;
trait Count { const SEATS: usize = 1; }
impl Count for Ticket {}
macro_rules! seats { () => { impl Ticket { const SEATS: usize = 0; } }; }
fn helper() { seats!(); } // rustviz: hide

#[derive(Clone)]
struct Pass;
trait Choose { type Item; }
impl Choose for [(); 0] { type Item = i32; }
impl Choose for [(); 1] { type Item = String; }
impl<T: Copy> Copy for Pass where [(); Ticket::SEATS]: Choose<Item = T> {}

fn sell(mut x: Pass) {
    let y = x;
}
