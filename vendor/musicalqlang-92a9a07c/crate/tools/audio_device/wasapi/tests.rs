use super::{check, StreamError, DEVICE_INVALIDATED, RESOURCES_INVALIDATED};
use std::{cell::RefCell, collections::VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Call {
    Wait,
    Padding,
    Release,
    Stop,
}

#[derive(Clone, Copy)]
pub(crate) struct Injection {
    pub(crate) call: Call,
    pub(crate) target: usize,
    pub(crate) code: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct Observation {
    pub(crate) call: Call,
    pub(crate) first: usize,
    pub(crate) end: usize,
}

thread_local! {
    static INJECTIONS: RefCell<VecDeque<Injection>> = const { RefCell::new(VecDeque::new()) };
    static OBSERVATIONS: RefCell<Vec<Observation>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn inject<T>(
    injections: &[Injection],
    run: impl FnOnce() -> T,
) -> (T, Vec<Observation>) {
    INJECTIONS.with(|items| items.borrow_mut().extend(injections.iter().copied()));
    let result = run();
    INJECTIONS.with(|items| {
        assert!(
            items.borrow_mut().is_empty(),
            "injected call was not reached"
        )
    });
    let observations = OBSERVATIONS.with(|items| std::mem::take(&mut *items.borrow_mut()));
    (result, observations)
}

pub(super) fn fault(call: Call, first: usize, end: usize) -> Result<(), StreamError> {
    INJECTIONS.with(|items| {
        let mut items = items.borrow_mut();
        let Some(item) = items
            .front()
            .filter(|item| {
                item.call == call
                    && match call {
                        Call::Release => first <= item.target && item.target < end,
                        Call::Wait | Call::Padding | Call::Stop => first >= item.target,
                    }
            })
            .copied()
        else {
            return Ok(());
        };
        items.pop_front();
        OBSERVATIONS.with(|seen| seen.borrow_mut().push(Observation { call, first, end }));
        match call {
            Call::Wait => Err(StreamError::WaitTimeout),
            Call::Padding => check("IAudioClient::GetCurrentPadding", item.code as i32),
            Call::Release => check("IAudioRenderClient::ReleaseBuffer", item.code as i32),
            Call::Stop => check("IAudioClient::Stop", item.code as i32),
        }
    })
}

#[test]
fn recovery_classifies_only_native_invalidation() {
    for code in [
        DEVICE_INVALIDATED,
        RESOURCES_INVALIDATED,
        0x88890010,
        0x80070057,
    ] {
        let error = check("test operation", code as i32).unwrap_err();
        assert_eq!(
            error.invalidation().map(|entry| entry.code),
            matches!(code, DEVICE_INVALIDATED | RESOURCES_INVALIDATED).then_some(code)
        );
    }
    assert!(StreamError::WaitTimeout.invalidation().is_none());
    assert!(StreamError::Other("HRESULT 0x88890004".into())
        .invalidation()
        .is_none());
}
