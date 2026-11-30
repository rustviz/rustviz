// Two shared loans of one lender ending on one source line (#1440).
// In the three let-chains, a matching pattern copies the unused binding
// before is_empty returns. When the pattern fails, it skips the copy
// and the call. The enclosing if can also skip the whole condition.
// In the block expression, y4.len() returns before x4.len().
// In the last function, each arm releases the unused loan on entry.
// The loan used for formatting continues until that call returns.
// The lender stays borrowed until its remaining shared borrow ends.

fn let_chain(i: usize) {
    let v1 = vec![String::from("rust")];
    let x1 = &v1[0];
    if let Some(_y1) = v1.get(i) && x1.is_empty() {
    }
}

fn let_chain_in_arm(c: bool) {
    let v2 = vec![String::from("rust")];
    let x2 = &v2[0];
    if c {
        if let Some(_y2) = v2.first() && x2.is_empty() {
        }
    }
}

fn let_chain_in_else_if(c: bool, i: usize) {
    let v3 = vec![String::from("rust")];
    let x3 = &v3[0];
    if c {
        println!("{}", x3);
    } else if let Some(_y3) = v3.get(i) && x3.is_empty() {
    }
}

fn block_in_let() {
    let v4 = vec![String::from("rust")];
    let x4 = &v4[0];
    let n = { let y4 = &v4; y4.len() + x4.len() };
    println!("{}", n);
}

fn other_arm_end_while_shared(c: bool) {
    let s5 = String::from("x");
    let r5 = &s5;
    let x5 = &s5;
    if c {
        println!("{}", x5);
    } else {
        println!("{}", r5);
    }
}

fn main() {
    let_chain(0);
    let_chain(1);
    let_chain_in_arm(true);
    let_chain_in_else_if(false, 0);
    let_chain_in_else_if(false, 1);
    block_in_let();
    other_arm_end_while_shared(false);
}
