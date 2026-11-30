#![feature(try_blocks)]

struct Fields {
    taken: Result<String, ()>,
    kept: Box<String>,
}

fn assign(mut destination: Box<Box<String>>, source: Box<Box<String>>) {
    **destination = **source;
}

fn move_reference(boxed_ref: Box<Box<&mut String>>) {
    let reference = **boxed_ref;
    reference.push('!');
}

fn single_return(single_try: Box<Option<Option<String>>>) -> Option<String> {
    (*single_try)?
}

fn if_let_pattern(if_box: Box<Box<Option<String>>>, replace: bool) {
    if let Some(mut if_payload) = **if_box {
        if replace {
            if_payload = String::new();
        }
        drop(if_payload);
    }
}

fn match_pattern(match_box: Box<Box<Option<String>>>) -> String {
    match **match_box {
        Some(match_payload) => match_payload,
        None => String::new(),
    }
}

fn take(input: String) {
    drop(input);
}

fn calls(taken_box: Box<Box<String>>, dropped_box: Box<Box<String>>) {
    take(**taken_box);
    drop(**dropped_box);
}

fn try_fields(nested: Box<Box<Fields>>) -> Result<String, ()> {
    let output = nested.taken?;
    Ok(output)
}

fn try_tuple(tuple: Box<(Box<Box<Option<String>>>, String)>) -> Option<String> {
    let output = (**tuple.0)?;
    Some(output)
}

fn labeled_exit(exit_box: Box<Box<String>>, flag: bool) -> String {
    let output = 'result: {
        if flag {
            break 'result **exit_box;
        }
        String::new()
    };
    output
}

fn try_block(block_box: Box<Box<Option<String>>>) -> bool {
    let result: Option<String> = try {
        (**block_box)?
    };
    result.is_some()
}
