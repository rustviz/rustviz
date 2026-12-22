use std::mem;
enum Phase {
    Idle,
    Loading(String),
    Ready(String),
}
fn main() {
    let mut phase = Phase::Loading(String::from("map"));
    for _ in 0..2 {
        phase = match mem::replace(&mut phase, Phase::Idle) {
            Phase::Idle => Phase::Idle,
            Phase::Loading(file) => Phase::Ready(file),
            Phase::Ready(file) => {
                println!("showing {file}");
                Phase::Idle
            }
        };
    }
    println!("{}", matches!(phase, Phase::Idle));
}
