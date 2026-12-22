fn transpose(m: &mut [[i32; 3]; 3]) {
    for i in 0..3 {
        for j in i + 1..3 {
            let old = m[i][j];
            m[i][j] = m[j][i];
            m[j][i] = old;
        }
    }
}

fn main() {
    let mut m = [[1, 2, 3], [4, 5, 6], [7, 8, 9]];
    let before = m;
    transpose(&mut m);
    for row in m {
        println!("{row:?}");
    }
    println!("{}", before[0] == m[0]);
}
