//! One scope that works, one that waits and one that waits for a lock.
//!
//! Run it with `cargo run --release --example demo`.

use std::hint::black_box;
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

#[takoz::measure("sum_squares")]
fn sum_squares() -> u64 {
    (0..50_000_000).fold(0, |sum: u64, n| black_box(sum.wrapping_add(n * n)))
}

#[takoz::measure("fetch_user")]
fn fetch_user() {
    thread::sleep(Duration::from_millis(30)); // stands in for a network call
}

#[takoz::measure("save")]
fn save(file: &Mutex<()>) {
    let _file = {
        let _scope = takoz::scope("save: lock");
        file.lock().unwrap_or_else(PoisonError::into_inner)
    };
    thread::sleep(Duration::from_millis(10));
}

fn main() {
    black_box(sum_squares());
    for _ in 0..5 {
        fetch_user();
    }
    let file = Mutex::new(());
    thread::scope(|threads| {
        for _ in 0..4 {
            threads.spawn(|| save(&file));
        }
    });
    println!("{}", takoz::report());
}
