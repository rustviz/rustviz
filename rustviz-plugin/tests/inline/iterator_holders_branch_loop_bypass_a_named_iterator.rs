fn f(flag: bool, left: Vec<u8>, right: Vec<u8>) {
    for item in if flag { left.iter() } else { right.iter() } {
        std::hint::black_box(item);
    }
}
