//! In a file of its own: it clears what other tests measure.

use takoz::{report, reset, scope};

#[test]
fn forgets_what_has_ended() {
    let open = scope("open");
    drop(scope("live thread"));
    std::thread::spawn(|| drop(scope("finished thread")))
        .join()
        .unwrap();
    assert_eq!(report().scopes().len(), 2);

    reset();
    assert!(report().scopes().is_empty());

    drop(open);
    drop(scope("live thread"));
    let names: Vec<_> = report()
        .scopes()
        .iter()
        .map(|s| (s.name(), s.calls()))
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names.iter().all(|&(_, calls)| calls == 1), "{names:?}");
}
