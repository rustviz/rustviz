fn volume(size: Option<u32>, loud: bool) -> Option<u32> {
    let level;
    let base = size?;
    if loud {
        level = base * 2;
    } else {
        level = base;
    }
    Some(level)
}
