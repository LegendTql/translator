use translator_core::Jobs;

#[test]
fn start_cancels_previous() {
    let jobs = Jobs::new();
    let a = jobs.start(1);
    let b = jobs.start(2);
    assert!(a.is_cancelled());
    assert!(!b.is_cancelled());
}

#[test]
fn cancel_all_cancels_current() {
    let jobs = Jobs::new();
    let a = jobs.start(1);
    jobs.cancel_all();
    assert!(a.is_cancelled());
}
