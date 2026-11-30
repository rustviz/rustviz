fn match_before_then(r: &String, mut v: Vec<String>) -> Option<usize> {
    let s2 = v.remove(0);
    let s5 = if r.is_empty() {
        match &v[..] {
            [] => {}
            [x41, rest @ ..] => {}
        }
        s2
    } else {
        v.remove(0)
    };
    Some(0)
}

fn if_let_before_else(flag: bool, mut v: Vec<String>) -> String {
    let text = v.remove(0);
    let result = if flag {
        v.remove(0)
    } else {
        if let [first, rest @ ..] = &v[..] {
            println!("{first} {}", rest.len());
        }
        text
    };
    result
}

fn match_before_try(flag: bool, v: Vec<String>, input: Option<String>) -> Option<String> {
    let result = if flag {
        match &v[..] {
            [] => {}
            [first, rest @ ..] => {}
        }
        input?
    } else {
        String::new()
    };
    Some(result)
}

fn if_let_before_return(flag: bool, v: Vec<String>, text: String) -> String {
    let result = if flag {
        String::new()
    } else {
        if let [first, rest @ ..] = &v[..] {
            println!("{first} {}", rest.len());
        }
        return text;
    };
    result
}

fn short_circuit_before_tail(flag: bool, v: Vec<String>, after_and: String) -> String {
    let and_result = if flag {
        let _ = !v.is_empty() && {
            match &v[..] {
                [] => {}
                [first, rest @ ..] => {}
            }
            true
        };
        after_and
    } else {
        String::new()
    };
    and_result
}

fn match_before_tuple(flag: bool, v: Vec<String>, tuple_item: String) -> (String, u32) {
    let tuple_result = if flag {
        match &v[..] {
            [] => {}
            [first, rest @ ..] => {}
        }
        (tuple_item, 1)
    } else {
        (String::new(), 0)
    };
    tuple_result
}

fn match_before_destructure(flag: bool, v: Vec<String>, pair: (String, String)) -> (String, String) {
    let (left, right) = if flag {
        match &v[..] {
            [] => {}
            [first, rest @ ..] => {}
        }
        pair
    } else {
        (String::new(), String::new())
    };
    (left, right)
}

struct Wrapped { item: String }

fn if_let_before_struct(flag: bool, v: Vec<String>, field_item: String) -> Wrapped {
    let wrapped = match flag {
        true => {
            if let [first, rest @ ..] = &v[..] {
                println!("{first} {}", rest.len());
            }
            Wrapped { item: field_item }
        }
        false => Wrapped { item: String::new() },
    };
    wrapped
}

fn match_between_operands(flag: bool, v: Vec<String>, early: String, late: String) -> (String, String) {
    let output = if flag {
        (
            early,
            {
                match &v[..] {
                    [] => {}
                    [first, rest @ ..] => {}
                }
                late
            },
        )
    } else {
        (String::new(), String::new())
    };
    output
}
