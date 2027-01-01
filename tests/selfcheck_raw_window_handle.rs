#![cfg(feature = "raw-window-handle")]

use std::cell::Cell;
use std::num::NonZeroIsize;
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::Arc;

use raw_window_handle::{
    AndroidNdkWindowHandle, AppKitWindowHandle, DrmWindowHandle, GbmWindowHandle,
    HaikuWindowHandle, HandleError, HasWindowHandle, OhosNdkWindowHandle, OrbitalWindowHandle,
    RawWindowHandle, UiKitWindowHandle, WaylandWindowHandle, WebCanvasWindowHandle,
    WebOffscreenCanvasWindowHandle, WebWindowHandle, Win32WindowHandle, WinRtWindowHandle,
    WindowHandle, XcbWindowHandle, XlibWindowHandle,
};
use vitrum::{HasRawHwnd, Hwnd, WindowOf};

type Answer = Result<RawWindowHandle, HandleError>;

/// Gives its answers in turn, one per call.
struct Source {
    answers: Vec<Answer>,
    calls: Cell<usize>,
}

impl Source {
    fn new(answers: impl IntoIterator<Item = Answer>) -> Self {
        Self {
            answers: answers.into_iter().collect(),
            calls: Cell::new(0),
        }
    }
}

impl HasWindowHandle for Source {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let call = self.calls.replace(self.calls.get() + 1);
        match &self.answers[call % self.answers.len()] {
            // SAFETY: the handle is only read as a number, never used as a window.
            Ok(raw) => Ok(unsafe { WindowHandle::borrow_raw(*raw) }),
            Err(HandleError::NotSupported) => Err(HandleError::NotSupported),
            Err(_) => Err(HandleError::Unavailable),
        }
    }
}

fn win32(hwnd: isize, hinstance: Option<isize>) -> RawWindowHandle {
    let mut handle = Win32WindowHandle::new(NonZeroIsize::new(hwnd).expect("non-zero"));
    handle.hinstance = hinstance.and_then(NonZeroIsize::new);
    RawWindowHandle::Win32(handle)
}

/// Every non-zero shape of a handle: each bit alone and its neighbours, the ends, and a mixed run.
fn hwnds() -> Vec<isize> {
    let mut values = vec![0x1234, -1, isize::MIN, isize::MAX];
    for bit in 0..isize::BITS {
        let one = 1_isize << bit;
        values.extend([one, one.wrapping_neg(), !one, one.wrapping_sub(1)]);
    }
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    for _ in 0..1000 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        values.push(state as isize);
    }
    values.retain(|value| *value != 0);
    values
}

#[test]
fn win32_handle_gives_its_hwnd() {
    let values = hwnds();
    assert!(values.len() > 1200, "{}", values.len());
    for hwnd in values {
        for hinstance in [None, Some(0x77), Some(hwnd)] {
            let source = Source::new([Ok(win32(hwnd, hinstance))]);
            let got = WindowOf(&source).raw_hwnd();
            assert_eq!(got, Some(Hwnd(hwnd)), "{hwnd:#x} {hinstance:?}");
            // The same number through the older `isize` impl.
            assert_eq!(got, hwnd.raw_hwnd(), "{hwnd:#x}");
        }
    }
}

#[test]
fn other_platforms_and_errors_give_none() {
    let pointer = NonNull::new(0x1234 as *mut std::ffi::c_void).expect("non-null");
    let number = std::num::NonZeroU32::new(0x1234).expect("non-zero");
    // Every variant of 0.6 except Win32, each holding a number that looks like a handle.
    let others: [RawWindowHandle; 15] = [
        UiKitWindowHandle::new(pointer).into(),
        AppKitWindowHandle::new(pointer).into(),
        OrbitalWindowHandle::new(pointer).into(),
        OhosNdkWindowHandle::new(pointer).into(),
        XlibWindowHandle::new(0x1234).into(),
        XcbWindowHandle::new(number).into(),
        WaylandWindowHandle::new(pointer).into(),
        DrmWindowHandle::new(0x1234).into(),
        GbmWindowHandle::new(pointer).into(),
        WinRtWindowHandle::new(pointer).into(),
        WebWindowHandle::new(0x1234).into(),
        WebCanvasWindowHandle::new(pointer.cast()).into(),
        WebOffscreenCanvasWindowHandle::new(pointer.cast()).into(),
        AndroidNdkWindowHandle::new(pointer).into(),
        HaikuWindowHandle::new(pointer).into(),
    ];
    let errors = [HandleError::Unavailable, HandleError::NotSupported];
    let answers = others
        .into_iter()
        .map(Ok)
        .chain(errors.into_iter().map(Err));
    for (index, answer) in answers.enumerate() {
        let source = Source::new([answer]);
        assert_eq!(WindowOf(&source).raw_hwnd(), None, "case {index}");
    }
}

#[test]
#[allow(clippy::arc_with_non_send_sync)] // The pointer type is what is tested.
fn takes_unsized_smart_pointer_and_borrowed_sources() {
    let expected = Some(Hwnd(0x42));
    let source = || Source::new([Ok(win32(0x42, None))]);

    let dynamic: &dyn HasWindowHandle = &source();
    assert_eq!(WindowOf(dynamic).raw_hwnd(), expected);
    assert_eq!(WindowOf(&Box::new(source())).raw_hwnd(), expected);
    assert_eq!(WindowOf(&Arc::new(source())).raw_hwnd(), expected);

    let owner = source();
    let handle = owner.window_handle().expect("handle");
    assert_eq!(WindowOf(&handle).raw_hwnd(), expected);
}

#[test]
fn asks_the_source_on_every_call() {
    let source = Source::new([
        Ok(win32(1, None)),
        Err(HandleError::Unavailable),
        Ok(win32(2, None)),
    ]);
    let window = WindowOf(&source);
    assert_eq!(source.calls.get(), 0);
    assert_eq!(window.raw_hwnd(), Some(Hwnd(1)));
    assert_eq!(window.raw_hwnd(), None);
    assert_eq!(window.raw_hwnd(), Some(Hwnd(2)));
    assert_eq!(source.calls.get(), 3);
}

/// A downstream window type with both traits. A blanket impl over `HasWindowHandle` would stop this
/// from compiling, so the feature would break its users.
struct Downstream(Source);

impl HasWindowHandle for Downstream {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.0.window_handle()
    }
}

impl HasRawHwnd for Downstream {
    fn raw_hwnd(&self) -> Option<Hwnd> {
        Some(Hwnd(99))
    }
}

#[test]
fn a_type_keeps_its_own_impl_beside_the_wrapper() {
    let window = Downstream(Source::new([Ok(win32(5, None))]));
    assert_eq!(window.raw_hwnd(), Some(Hwnd(99)));
    assert_eq!(WindowOf(&window).raw_hwnd(), Some(Hwnd(5)));
}

#[test]
#[allow(clippy::arc_with_non_send_sync)] // The pointer type is what is tested.
fn works_through_any_pointer_and_as_a_trait_object() {
    fn generic(window: impl HasRawHwnd) -> Option<Hwnd> {
        window.raw_hwnd()
    }
    let expected = Some(Hwnd(0x42));
    let source = || Source::new([Ok(win32(0x42, None))]);

    let rc: Rc<dyn HasWindowHandle> = Rc::new(source());
    let arc: Arc<dyn HasWindowHandle> = Arc::new(source());
    let mut owned = source();
    assert_eq!(generic(WindowOf(&rc)), expected);
    assert_eq!(generic(WindowOf(&arc)), expected);
    assert_eq!(generic(WindowOf(&Box::new(Arc::clone(&arc)))), expected);
    assert_eq!(generic(WindowOf(&&source())), expected);
    assert_eq!(generic(WindowOf(&&mut owned)), expected);

    let kept = source();
    let boxed: Box<dyn HasRawHwnd + '_> = Box::new(WindowOf(&kept));
    assert_eq!(boxed.raw_hwnd(), expected);
}
