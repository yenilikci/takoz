//! The `#[measure]` macro on the kinds of function people write.

use std::error::Error;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use takoz::measure;

fn ready<F: Future>(future: F) -> F::Output {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("not ready"),
    }
}

fn calls(name: &str) -> u64 {
    let report = takoz::report();
    let mut scopes = report.scopes().iter();
    scopes
        .find(|scope| scope.name() == name)
        .map_or(0, takoz::ScopeStats::calls)
}

/// Doc comments and other attributes stay.
#[measure]
#[must_use]
pub fn generic<T, F: Fn(T) -> T>(value: T, change: F) -> T
where
    T: Clone,
{
    change(value.clone())
}

#[measure("early")]
fn early(text: &str) -> Result<i32, std::num::ParseIntError> {
    let number: i32 = text.parse()?;
    if number < 0 {
        return Ok(0);
    }
    Ok(number)
}

struct Client(u32);

impl Client {
    #[measure("Client::get")]
    async fn get<'a>(&'a self, key: &'a str) -> Option<&'a str> {
        (self.0 > 0).then_some(key)
    }

    #[measure("Client::take")]
    async fn take(mut self) -> u32 {
        self.0 += 1;
        self.0
    }
}

#[measure]
async fn coerces(text: &str) -> Result<i32, Box<dyn Error + Send + Sync>> {
    if text.is_empty() {
        return Err("empty".into());
    }
    Ok(text.parse()?)
}

#[measure("boxed")]
async fn boxed<F: Fn(u8) -> u8 + 'static, T>(change: F, _: T) -> Box<dyn Fn(u8) -> u8>
where
    T: Copy,
{
    Box::new(change)
}

#[measure("opaque")]
async fn opaque() -> impl Iterator<Item = u8> {
    0..3
}

#[measure("unit")]
async fn unit() {}

#[measure]
fn r#match() {}

#[test]
fn measures_plain_functions() {
    assert_eq!(generic(1, |n| n + 1), 2);
    assert_eq!(calls("measure::generic"), 1);
    assert_eq!(early("-4"), Ok(0));
    assert!(early("x").is_err());
    assert_eq!(calls("early"), 2);
    r#match();
    assert_eq!(calls("measure::match"), 1);
}

#[test]
fn measures_async_functions() {
    assert_eq!(ready(Client(1).get("key")), Some("key"));
    assert_eq!(calls("Client::get"), 1);
    assert_eq!(ready(Client(1).take()), 2);
    assert_eq!(ready(coerces("7")).unwrap(), 7);
    assert!(ready(coerces("")).is_err());
    assert!(ready(coerces("x")).is_err());
    assert_eq!(calls("measure::coerces"), 3);
    assert_eq!(ready(boxed(|n| n + 1, ()))(1), 2);
    assert_eq!(ready(opaque()).count(), 3);
    ready(unit());
    assert_eq!(calls("unit"), 1);
}

#[test]
fn measured_futures_stay_send() {
    fn is_send<T: Send>(_: &T) {}
    is_send(&coerces("7"));
}
