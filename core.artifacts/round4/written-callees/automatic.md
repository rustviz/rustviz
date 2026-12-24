# Names with no written operation of their own

The 37-rule reader on written46c reports 3,967 method names in 1,670 programs. 1,380 are `deref` and 357 are `deref_mut`. These include explicit stars. No new name has been chosen for the automatic operations.

**Which wording should the page use when there is no written operation at all?** The first case has a coercion. The next four have a receiver adjustment. An adjustment can create a different reference from the one a method returns. The two events need to keep their evidence separate.

## Findings by method

| Compiler name | Findings |
|---|---:|
| `deref` | 1380 |
| `index` | 610 |
| `deref_mut` | 357 |
| `index_mut` | 312 |
| `branch` | 293 |
| `call` | 287 |
| `eq` | 232 |
| `call_once` | 141 |
| `call_mut` | 115 |
| `add` | 87 |
| `add_assign` | 53 |
| `gt` | 28 |
| `ne` | 24 |
| `mul` | 21 |
| `lt` | 6 |
| `sub` | 5 |
| `rem` | 4 |
| `neg` | 4 |
| `sub_assign` | 2 |
| `ge` | 2 |
| `le` | 2 |
| `bitand` | 2 |

## A coercion with no method call

`inline__visible_receivers_deref_converts_the_format_result_to_str`

```rust
pub fn f(n:usize) {
    let w: &str = &format!("{n}!");
    println!("{w}");
}
```

- L2 at `the_temporary_String@L2:dot:acquire+borrow` — The temporary String gets a String. deref borrows the temporary String immutably.

## An immutable receiver

`no_drop_iter`

```rust
fn main() {
    let w = vec![1, 2, 3];
    let it2 = w.iter();
    let n = it2.len();
}
```

- L3 at `w@L3:dot:borrow` — deref borrows w immutably.

## An immutable receiver in a chain

`book__m_12_method_chain_trim_len`

```rust
fn main() {
    let s = String::from("  hi  ");
    let n = s.trim().len();
    println!("{}", n);
}
```

- L3 at `s@L3:dot:borrow+return` — deref borrows s immutably. The immutable borrow of s ends here.

## A mutable receiver

`inline__iterator_holders_continuation_use_of_fresh_local_2`

```rust
fn f(mut v: Vec<i32>) {
    let mut it = v.iter_mut();
    let x = it.next();
    v.push(4);
}
```

- L2 at `v@L2:dot:borrow` — deref_mut borrows v mutably.

## A guard used as a receiver

`inline__brief_conditions_borrowed_referent_still_accepts_refcell_borrow_mut`

```rust
use std::cell::RefCell;
fn f(c: &mut RefCell<String>) {
    let r = &*c;
    c.borrow_mut().clear();
    drop(r);
}
```

- L4 at `the_temporary_RefMut<'_,_String>@L4:dot:acquire+borrow+owner_go_out_of_scope+return` — The temporary RefMut<'_, String> gets a RefMut<'_, String>. deref_mut borrows the temporary RefMut<'_, String> mutably. The mutable borrow of the temporary RefMut<'_, String> ends here. The immutable borrow of what c points to ends here. What c points to is borrowed immutably by r. Until L5, you can only read what c points to or borrow it immutably. The temporary RefMut<'_, String> goes out of scope. Its RefMut<'_, String> is dropped here.

## An explicit star for comparison

`book__x05_refcell_deref_assign`

```rust
use std::cell::RefCell;

fn main() {
    let c = RefCell::new(5);
    *c.borrow_mut() += 1;
    println!("{:?}", c);
}
```

- L5 at `the_temporary_RefMut<'_,_i32>@L5:dot:acquire+borrow+owner_go_out_of_scope+return` — The temporary RefMut<'_, i32> gets a RefMut<'_, i32>. deref_mut borrows the temporary RefMut<'_, i32> mutably. The mutable borrow of the temporary RefMut<'_, i32> ends here. The immutable borrow of c ends here. The temporary RefMut<'_, i32> goes out of scope. Its RefMut<'_, i32> is dropped here.

## An explicit closure call

`book__c13_03_fnmut_counter`

```rust
fn main() {
    let mut count = 0;
    let mut inc = || count += 1;
    inc();
    inc();
    println!("{}", count);
}
```

- L4 at `inc@L4:dot:borrow` — call_mut borrows inc mutably until it returns.
- L5 at `inc@L5:dot:borrow+return` — call_mut borrows inc mutably until it returns. inc isn't used after this, so the mutable borrow of count ends here.
