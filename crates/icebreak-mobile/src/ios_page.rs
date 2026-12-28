//! A page Icebreak serves itself, a captcha, in Safari's own view over the
//! window (`SFSafariViewController`). Opened in Safari, the page would leave
//! Icebreak in the background, which iOS suspends within seconds, and nothing
//! would answer it.

use std::{cell::RefCell, ffi::c_void, ptr};

use rune_objc::{
    AnyObject, BOOL, NO, Retained, YES, autoreleasepool,
    foundation::{NSString, NSThread, NSURL},
    from_objc_bool, lookup_class, msg_send,
};

// Loads the framework, whose class is looked up by name.
#[link(name = "SafariServices", kind = "framework")]
unsafe extern "C" {}

#[repr(C)]
struct Queue {
    _private: [u8; 0],
}

unsafe extern "C" {
    static _dispatch_main_q: Queue;
    fn dispatch_async_f(
        queue: *const Queue,
        context: *mut c_void,
        work: unsafe extern "C" fn(*mut c_void),
    );
}

thread_local! {
    /// The page shown, by its address, on the main thread alone.
    static SHOWN: RefCell<Option<(String, Retained<AnyObject>)>> = const { RefCell::new(None) };
}

/// Shows the page at `url`; false where it can't, which leaves it to Safari.
pub fn show(url: &str) -> bool {
    if !NSThread::is_main_thread() {
        return false;
    }
    dismiss(None);
    // SAFETY: UIKit's calls are made on the main thread, checked above, each
    // with the types its header declares, and every pointer is checked for nil
    // before it's used.
    autoreleasepool(|| unsafe {
        let Some(presenter) = presenter() else {
            return false;
        };
        let (Some(address), Some(class)) = (
            NSURL::with_string(&NSString::from_str(url)),
            lookup_class(c"SFSafariViewController"),
        ) else {
            return false;
        };
        let made: *mut AnyObject = msg_send![class, alloc];
        let made: *mut AnyObject = msg_send![made, initWithURL: address.as_ptr()];
        let Some(page) = Retained::from_retained(made) else {
            return false;
        };
        let _: () = msg_send![
            presenter,
            presentViewController: page.as_ptr(),
            animated: YES,
            completion: ptr::null::<AnyObject>()
        ];
        SHOWN.with(|shown| *shown.borrow_mut() = Some((url.to_owned(), page)));
        true
    })
}

/// Closes the page at `url` if it still shows, from any thread.
pub fn close(url: &str) {
    unsafe extern "C" fn work(context: *mut c_void) {
        // SAFETY: the box `close` gave up, which the queue hands over once.
        let url = unsafe { Box::from_raw(context.cast::<String>()) };
        dismiss(Some(&url));
    }
    let context = Box::into_raw(Box::new(url.to_owned()));
    // SAFETY: the main queue lives as long as the process, and `work` takes
    // the box back.
    unsafe { dispatch_async_f(&raw const _dispatch_main_q, context.cast(), work) };
}

/// Closes the page shown, if it's the one at `url` when one is named. Done
/// has closed it already when the person pressed that, and this does nothing.
/// On the main thread.
fn dismiss(url: Option<&str>) {
    let page = SHOWN.with(|shown| {
        shown
            .borrow_mut()
            .take_if(|(at, _)| url.is_none_or(|url| at.as_str() == url))
    });
    let Some((_, page)) = page else { return };
    // SAFETY: as `show`'s, on the main thread. Without an animation, so that
    // another page can be shown at once.
    autoreleasepool(|| unsafe {
        let from: *mut AnyObject = msg_send![&*page, presentingViewController];
        if !from.is_null() {
            let _: () = msg_send![
                from,
                dismissViewControllerAnimated: NO,
                completion: ptr::null::<AnyObject>()
            ];
        }
    });
}

/// The topmost view controller of the app's key window.
///
/// # Safety
///
/// On the main thread, inside an autorelease pool that outlives the result.
unsafe fn presenter() -> Option<*mut AnyObject> {
    // SAFETY: the caller's.
    unsafe {
        let app: *mut AnyObject = msg_send![lookup_class(c"UIApplication")?, sharedApplication];
        let windows: *mut AnyObject = msg_send![app, windows];
        let count: usize = msg_send![windows, count];
        for index in 0..count {
            let window: *mut AnyObject = msg_send![windows, objectAtIndex: index];
            let key: BOOL = msg_send![window, isKeyWindow];
            if !from_objc_bool(key) {
                continue;
            }
            let mut top: *mut AnyObject = msg_send![window, rootViewController];
            while !top.is_null() {
                let over: *mut AnyObject = msg_send![top, presentedViewController];
                if over.is_null() {
                    return Some(top);
                }
                top = over;
            }
        }
        None
    }
}
