struct Fields<T> {
    taken: T,
    kept: String,
}

fn direct(
    single: Box<String>,
    double: Box<Box<String>>,
    triple: Box<Box<Box<String>>>,
    fields: Box<Fields<String>>,
) {
    let one = *single;
    let two = **double;
    let three = ***triple;
    let field = (*fields).taken;
    drop((one, two, three, field));
}

fn arms(
    take: bool,
    arm_single: Box<String>,
    arm_double: Box<Box<String>>,
    arm_triple: Box<Box<Box<String>>>,
    arm_fields: Box<Fields<String>>,
) {
    let one = match take {
        true => *arm_single,
        false => return,
    };
    let two = match take {
        true => **arm_double,
        false => return,
    };
    let three = match take {
        true => ***arm_triple,
        false => return,
    };
    let field = match take {
        true => (*arm_fields).taken,
        false => return,
    };
    drop((one, two, three, field));
}

fn try_single(try_one: Box<Option<String>>) -> Option<usize> {
    let one = (*try_one)?;
    Some(one.len())
}

fn try_double(try_two: Box<Box<Result<String, String>>>) -> Result<usize, String> {
    let two = (**try_two)?;
    Ok(two.len())
}

fn try_triple(try_three: Box<Box<Box<Option<String>>>>) -> Option<usize> {
    let three = (***try_three)?;
    Some(three.len())
}

fn try_field(try_fields: Box<Fields<Result<String, String>>>) -> Result<usize, String> {
    let field = (*try_fields).taken?;
    Ok(field.len())
}

fn return_nested(returned: Box<Box<String>>) -> String {
    **returned
}

fn return_try(returned_try: Box<Box<Option<Option<String>>>>) -> Option<String> {
    (**returned_try)?
}
