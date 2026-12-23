pub fn f(a: Option<i32>, b: Option<i32>) -> Option<i32> {
 let x;
 if a? > 0 { x = 1 } else { x = 2 }
 let y = b?;
 Some(x + y)
}
