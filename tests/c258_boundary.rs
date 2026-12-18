use musicalqcompiler::public_handoff::boundary::{connection, Receipt, RequestError, Slot};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Barrier,
    },
    thread,
};

#[test]
fn one_boundary_request_keeps_its_receipt_until_consumed() {
    let (mut control, mut selector) = connection(Slot::First);
    assert_eq!(selector.begin_callback(), Slot::First);
    assert_eq!(control.take_receipt(), None);
    control.request(Slot::Second).unwrap();
    assert_eq!(control.request(Slot::First), Err(RequestError::Busy));
    assert_eq!(control.take_receipt(), None);
    assert!(control.cancel());
    assert!(!control.cancel());
    assert_eq!(selector.begin_callback(), Slot::First);
    assert_eq!(control.request(Slot::Second), Err(RequestError::Busy));
    assert_eq!(
        control.take_receipt(),
        Some(Receipt::Cancelled(Slot::Second))
    );
    assert_eq!(control.take_receipt(), None);

    control.request(Slot::Second).unwrap();
    assert_eq!(selector.begin_callback(), Slot::Second);
    assert!(!control.cancel());
    assert_eq!(selector.begin_callback(), Slot::Second);
    assert_eq!(control.request(Slot::First), Err(RequestError::Busy));
    assert_eq!(
        control.take_receipt(),
        Some(Receipt::Selected(Slot::Second))
    );
    control.request(Slot::Second).unwrap();
    assert_eq!(selector.begin_callback(), Slot::Second);
    assert_eq!(
        control.take_receipt(),
        Some(Receipt::Selected(Slot::Second))
    );
    control.request(Slot::First).unwrap();
    assert_eq!(selector.begin_callback(), Slot::First);
    assert_eq!(control.take_receipt(), Some(Receipt::Selected(Slot::First)));
}

#[test]
fn shutdown_resolves_outstanding_requests_and_preserves_finished_receipts() {
    for resolve in [None, Some(true), Some(false)] {
        let (mut control, mut selector) = connection(Slot::Second);
        control.request(Slot::First).unwrap();
        let receipt = match resolve {
            None => Receipt::Closed(Slot::First),
            Some(true) => {
                assert!(control.cancel());
                Receipt::Cancelled(Slot::First)
            }
            Some(false) => {
                assert_eq!(selector.begin_callback(), Slot::First);
                Receipt::Selected(Slot::First)
            }
        };
        drop(selector);
        assert!(!control.cancel());
        assert_eq!(control.request(Slot::Second), Err(RequestError::Closed));
        assert_eq!(control.take_receipt(), Some(receipt));
        assert_eq!(control.take_receipt(), None);
        assert_eq!(control.request(Slot::Second), Err(RequestError::Closed));
    }
    let (mut control, mut selector) = connection(Slot::Second);
    control.request(Slot::First).unwrap();
    drop(control);
    assert_eq!(selector.begin_callback(), Slot::Second);
}

#[test]
fn cancellation_and_selection_have_one_winner_across_threads() {
    const ROUNDS: usize = 4096;
    let (mut control, mut selector) = connection(Slot::First);
    let barrier = Arc::new(Barrier::new(2));
    let selected_second = Arc::new(AtomicBool::new(false));
    let consumer_barrier = barrier.clone();
    let observed = selected_second.clone();
    let runner = thread::spawn(move || {
        for _ in 0..ROUNDS {
            consumer_barrier.wait();
            observed.store(selector.begin_callback() == Slot::Second, Ordering::Release);
            consumer_barrier.wait();
        }
    });
    let mut active = Slot::First;
    let mut cancellations = 0;
    for _ in 0..ROUNDS {
        let request = if active == Slot::First {
            Slot::Second
        } else {
            Slot::First
        };
        control.request(request).unwrap();
        barrier.wait();
        let cancelled = control.cancel();
        barrier.wait();
        let receipt = control.take_receipt().unwrap();
        if cancelled {
            cancellations += 1;
            assert_eq!(receipt, Receipt::Cancelled(request));
        } else {
            assert_eq!(receipt, Receipt::Selected(request));
            active = request;
        }
        assert_eq!(
            selected_second.load(Ordering::Acquire),
            active == Slot::Second
        );
    }
    runner.join().unwrap();
    println!(
        "{ROUNDS} races: {cancellations} cancellations and {} selections",
        ROUNDS - cancellations
    );
}
