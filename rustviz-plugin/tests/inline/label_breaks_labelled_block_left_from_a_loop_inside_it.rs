fn f(name: String) {
    'all: {
        for i in 0..3 {
            if i > 1 {
                break 'all;
            }
        }
        drop(name);
    }
    println!("end");
}
