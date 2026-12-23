fn reset(counter: &mut u32, force: bool) {
    if force || *counter > 99 {
        *counter = 0;
    }
    *counter += 1;
}
