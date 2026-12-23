fn unwrap_label(opt: Option<String>) -> String {
    'blk: {
        if let Some(s) = opt {
            break 'blk s;
        }
        panic!("missing");
    }
}
