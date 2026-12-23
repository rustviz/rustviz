fn refill(tank: &mut Vec<u32>, amount: u32) -> bool {
    if tank.is_empty() {
        tank.push(amount);
    } else if amount == 0 {
        return false;
    } else {
        tank.clear();
    }
    tank.push(1);
    true
}
