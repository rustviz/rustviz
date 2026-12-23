fn add_one(count: &mut u32) {
    *count += 1;
}

fn visit(count: &mut u32, friend: bool) {
    add_one(count);
    if friend {
        add_one(count);
        if *count > 10 {
            *count = 10;
        }
    }
    println!("{count} visits");
}
