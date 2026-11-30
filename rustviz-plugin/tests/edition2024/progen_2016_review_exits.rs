fn take<T>(_value: T) {}

fn two_breaks(value: Option<String>, take_value: bool) {
    'out: {
        if let Some(p) = value {
            if take_value {
                take(p);
                break 'out;
            }
            break 'out;
        }
        take(value);
    }
}

fn return_or_break(value: Option<String>, take_value: bool) {
    'out: {
        if let Some(p) = value {
            if take_value {
                take(p);
                return;
            }
            break 'out;
        }
        take(value);
    }
}
