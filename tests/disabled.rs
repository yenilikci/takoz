//! Without the `enabled` feature the same code runs and nothing is measured.
#![cfg(not(feature = "enabled"))]

#[takoz::measure]
async fn answer() -> u32 {
    let _scope = takoz::scope("scope");
    42
}

#[test]
fn measures_nothing() {
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    let answer = std::pin::pin!(answer()).poll(&mut cx);
    assert_eq!(answer, std::task::Poll::Ready(42));
    assert_eq!(size_of::<takoz::Scope>(), 0);
    takoz::reset();
    assert!(takoz::report().scopes().is_empty());
}
