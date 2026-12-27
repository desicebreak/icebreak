use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::frame::Color;

/// A memfd stands in for a DMA-BUF: any file crosses the socket alike.
fn buffer(id: u64) -> Arc<DmabufBuffer> {
    let fd = rustix::fs::memfd_create("frame", rustix::fs::MemfdFlags::CLOEXEC).unwrap();
    rustix::fs::ftruncate(&fd, 64 * 48 * 3 / 2).unwrap();
    let uv = fd.try_clone().unwrap();
    Arc::new(DmabufBuffer {
        id,
        fourcc: crate::frame::DRM_FORMAT_NV12,
        width: 64,
        height: 48,
        color: Color::pq(Some(1000)),
        planes: vec![
            DmabufPlane {
                fd,
                offset: 0,
                stride: 64,
                modifier: 0,
            },
            DmabufPlane {
                fd: uv,
                offset: 64 * 48,
                stride: 64,
                modifier: 0,
            },
        ],
    })
}

fn frame(buffer: &Arc<DmabufBuffer>, released: &Arc<AtomicUsize>) -> DmabufFrame {
    let released = released.clone();
    DmabufFrame {
        buffer: buffer.clone(),
        orientation: Orientation::default(),
        hold: Hold::new(move || {
            released.fetch_add(1, Ordering::SeqCst);
        }),
    }
}

fn inode(fd: &OwnedFd) -> u64 {
    rustix::fs::fstat(fd).unwrap().st_ino
}

#[test]
fn pictures_cross_with_their_buffers_once() {
    let (receiver, worker) = pair().unwrap();
    let mut sender = FrameSender::new(worker);
    let released = Arc::new(AtomicUsize::new(0));
    let (a, b) = (buffer(1), buffer(2));
    assert!(receiver.take().unwrap().is_none());

    assert!(sender.send(frame(&a, &released)).unwrap());
    let first = receiver.take().unwrap().expect("a picture");
    assert_eq!(first.buffer.id, 1);
    assert_eq!((first.buffer.width, first.buffer.height), (64, 48));
    assert_eq!(first.buffer.color, a.color);
    assert_eq!(first.buffer.planes[1].offset, 64 * 48);
    // The same file, not a copy.
    assert_eq!(inode(&first.buffer.planes[0].fd), inode(&a.planes[0].fd));

    // Two more: the window gets the newest and lets the older go unshown.
    assert!(sender.send(frame(&b, &released)).unwrap());
    assert!(sender.send(frame(&a, &released)).unwrap());
    let newest = receiver.take().unwrap().expect("a picture");
    assert_eq!(newest.buffer.id, 1);
    assert!(Arc::ptr_eq(&newest.buffer, &first.buffer), "imported once");
    drop(first);
    sender.poll().unwrap();
    assert_eq!(released.load(Ordering::SeqCst), 2);
    assert_eq!(sender.held(), 1);
    drop(newest);
    assert_eq!(sender.held(), 0, "hears it without sending another");
    assert_eq!(released.load(Ordering::SeqCst), 3);
}

#[test]
fn stops_sending_to_a_window_that_takes_nothing() {
    let (receiver, worker) = pair().unwrap();
    let mut sender = FrameSender::new(worker);
    let released = Arc::new(AtomicUsize::new(0));
    let a = buffer(7);
    for _ in 0..MOST_HELD {
        assert!(sender.send(frame(&a, &released)).unwrap());
    }
    // Dropped here, which gives its buffer back at once.
    assert!(!sender.send(frame(&a, &released)).unwrap());
    assert_eq!(released.load(Ordering::SeqCst), 1);
    assert!(!sender.unseen(), "not yet a while");
    std::thread::sleep(UNSEEN_AFTER);
    assert!(sender.unseen());
    // The window takes the newest again: the rest are let go.
    drop(receiver.take().unwrap());
    sender.poll().unwrap();
    assert_eq!(sender.held(), 0);
    assert!(!sender.unseen());
}

/// The window lets go of every picture while the stream rests, which sends
/// none to learn it: the stream isn't unseen, though what it held is old.
#[test]
fn a_resting_stream_hears_the_window_took_its_pictures() {
    let (receiver, worker) = pair().unwrap();
    let mut sender = FrameSender::new(worker);
    let released = Arc::new(AtomicUsize::new(0));
    let a = buffer(5);
    for _ in 0..MOST_HELD {
        assert!(sender.send(frame(&a, &released)).unwrap());
    }
    std::thread::sleep(UNSEEN_AFTER);
    // The window takes the newest, which lets the others go.
    drop(receiver.take().unwrap());
    assert!(!sender.unseen(), "the window took them");
    assert_eq!(sender.held(), 0);
}

/// Several streams share a socket, such as a call's cameras: each takes its
/// own newest picture, and one the window doesn't take stops alone.
#[test]
fn streams_share_a_socket_and_each_keeps_its_newest() {
    let (receiver, worker) = pair().unwrap();
    let (one, two) = (receiver.stream(1), receiver.stream(2));
    let mut sender = FrameSender::new(worker);
    let released = Arc::new(AtomicUsize::new(0));
    let (a, b) = (buffer(1), buffer(2));
    assert!(sender.send_in(1, frame(&a, &released)).unwrap());
    assert!(sender.send_in(2, frame(&b, &released)).unwrap());
    assert!(sender.send_in(2, frame(&b, &released)).unwrap());
    // Taking one stream's picture reads the socket for all of them.
    let first = one.take().unwrap().expect("stream 1's picture");
    assert_eq!(first.buffer.id, 1);
    assert!(one.take().unwrap().is_none());
    let second = two.take().unwrap().expect("stream 2's newest");
    assert_eq!(second.buffer.id, 2);
    sender.poll().unwrap();
    assert_eq!(released.load(Ordering::SeqCst), 1, "stream 2's older one");

    // Stream 1 stops taking: only it is held back.
    for _ in 0..MOST_HELD - 1 {
        assert!(sender.send_in(1, frame(&a, &released)).unwrap());
    }
    assert!(!sender.send_in(1, frame(&a, &released)).unwrap());
    assert!(sender.send_in(2, frame(&b, &released)).unwrap());
    std::thread::sleep(UNSEEN_AFTER);
    assert!(sender.unseen_in(1));
    assert!(!sender.unseen_in(2));

    // A stream's receiver that goes lets its waiting picture go.
    drop(two.take().unwrap());
    assert!(sender.send_in(2, frame(&b, &released)).unwrap());
    assert!(one.take().unwrap().is_some());
    sender.poll().unwrap();
    let before = released.load(Ordering::SeqCst);
    drop(two);
    sender.poll().unwrap();
    assert_eq!(released.load(Ordering::SeqCst), before + 1);
}

#[test]
fn forgets_buffers_and_notices_the_worker_go() {
    let (receiver, worker) = pair().unwrap();
    let mut sender = FrameSender::new(worker);
    let released = Arc::new(AtomicUsize::new(0));
    let a = buffer(3);
    sender.send(frame(&a, &released)).unwrap();
    drop(receiver.take().unwrap());
    sender.forget(3).unwrap();
    // Not sent again unasked: a picture in a forgotten buffer is an error.
    sender.sent.insert(3);
    sender.send(frame(&a, &released)).unwrap();
    assert!(receiver.take().is_err());
    drop(sender);
    assert!(receiver.take().is_err());
}

/// A video file's pictures say when they show, and the window says when
/// nothing shows them, which the worker hears once per change.
#[test]
fn carries_a_pictures_time_and_whether_anything_shows_it() {
    let (receiver, worker_end) = pair().unwrap();
    let mut sender = FrameSender::new(worker_end);
    let buffer = buffer(7);
    let released = Arc::new(AtomicUsize::new(0));
    assert!(sender.send_timed(frame(&buffer, &released), 1_234).unwrap());
    let (picture, time) = receiver.take_timed().unwrap().expect("a picture");
    assert_eq!(time, Some(1_234));
    drop(picture);
    assert!(sender.send(frame(&buffer, &released)).unwrap());
    assert_eq!(receiver.take_timed().unwrap().expect("a picture").1, None);
    assert!(!sender.hidden());
    receiver.set_hidden(true);
    receiver.set_hidden(true);
    assert!(sender.hidden());
    receiver.set_hidden(false);
    assert!(!sender.hidden());
}
