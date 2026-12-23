fn wait(name: String, ready: &[bool]) -> usize {
    let mut turn = 0;
    while turn < ready.len() {
        if ready[turn] {
            println!("{name} is ready");
            return turn;
        }
        turn += 1;
    }
    println!("{name} never came");
    turn
}
