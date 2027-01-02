fn keep_the_address(open: bool, skip: bool, mut first: String, mut second: String) {
    let mut page = &mut first;
    let saved = page;
    while open {
        if skip {
            continue;
        }
        page = &mut second;
    }
    let next = saved;
}
