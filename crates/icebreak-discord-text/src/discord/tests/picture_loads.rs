use super::*;
use icebreak_model::chat::Picture;

#[test]
fn a_frames_layers_decode_larger_than_a_decorations_still() {
    let cdn = "https://cdn.discordapp.com/media/v1/collectibles-shop";
    assert!(is_frame_layer(&format!("{cdn}/9/a/static")));
    assert!(!is_frame_layer(&format!("{cdn}/9/static")));
    assert!(!is_frame_layer(
        "https://cdn.discordapp.com/banners/1/a.png"
    ));
}

#[tokio::test]
async fn cancelled_turn_waits_are_removed_independently_in_the_same_batch() {
    let turns = Turns::new(1);
    let batch = Arc::new(AtomicU64::new(1));
    let held = turns.take(&batch).await.unwrap();
    let mut first = Box::pin(turns.take(&batch));
    let mut second = Box::pin(turns.take(&batch));
    assert!(futures_util::poll!(&mut first).is_pending());
    assert!(futures_util::poll!(&mut second).is_pending());
    assert_eq!(turns.state().waiting.len(), 2);

    drop(first);
    assert_eq!(
        turns.state().waiting.len(),
        1,
        "cancellation removes its wait now"
    );
    let mut replacement = Box::pin(turns.take(&batch));
    assert!(futures_util::poll!(&mut replacement).is_pending());
    drop(second);
    assert_eq!(
        turns.state().waiting.len(),
        1,
        "the new wait has its own identity"
    );

    drop(held);
    drop(replacement.await.unwrap());
    assert!(turns.state().waiting.is_empty());
    assert_eq!(turns.state().free, 1);
    assert_eq!(Arc::strong_count(&turns), 1);
}

#[tokio::test]
async fn cancelling_an_unread_granted_turn_returns_it() {
    let turns = Turns::new(1);
    let batch = Arc::new(AtomicU64::new(1));
    let held = turns.take(&batch).await.unwrap();
    let mut waiting = Box::pin(turns.take(&batch));
    assert!(futures_util::poll!(&mut waiting).is_pending());
    drop(held);
    assert!(
        turns.state().waiting.is_empty(),
        "the receiver now owns the turn"
    );
    assert_eq!(turns.state().free, 0);

    drop(waiting);
    assert_eq!(turns.state().free, 1);
    drop(turns.take(&batch).await.unwrap());
    assert_eq!(Arc::strong_count(&turns), 1);
}

#[tokio::test]
async fn failed_turn_handoffs_do_not_leak_the_scheduler() {
    let turns = Turns::new(1);
    let batch = Arc::new(AtomicU64::new(1));
    let held = turns.take(&batch).await.unwrap();
    // Model cancellation racing a handoff, after the sender was chosen
    // but before it can deliver. Normal cancellations remove themselves.
    for _ in 0..256 {
        let (ready, receiver) = tokio::sync::oneshot::channel();
        drop(receiver);
        turns.state().waiting.push(TurnWaiter {
            identity: Arc::new(()),
            batch: batch.clone(),
            ready,
        });
    }
    let mut live = Box::pin(turns.take(&batch));
    assert!(futures_util::poll!(&mut live).is_pending());
    drop(held);
    drop(live.await.unwrap());
    assert!(turns.state().waiting.is_empty());
    assert_eq!(turns.state().free, 1);
    assert_eq!(Arc::strong_count(&turns), 1, "no forgotten handoff Arcs");
    let weak = Arc::downgrade(&turns);
    drop(turns);
    assert!(weak.upgrade().is_none(), "the scheduler can be destroyed");
}

#[tokio::test]
async fn queued_downloads_recheck_backoff_without_holding_a_turn_asleep() {
    let turns = Turns::new(1);
    let batch = Arc::new(AtomicU64::new(1));
    let backoff = Mutex::new(Backoff::default());
    let held = turns.take(&batch).await.unwrap();
    let mut downloading = Box::pin(download_turn(&turns, &batch, &backoff));
    assert!(futures_util::poll!(&mut downloading).is_pending());
    assert_eq!(turns.state().waiting.len(), 1);

    // A sibling fails after this request already passed its first check.
    locked(&backoff).until = Some(Instant::now() + Duration::from_secs(3600));
    drop(held);
    assert!(futures_util::poll!(&mut downloading).is_pending());
    assert!(turns.state().waiting.is_empty());
    assert_eq!(
        turns.state().free,
        1,
        "sleeping must release the network slot"
    );
    drop(turns.take(&batch).await.unwrap());
    drop(downloading);
    assert_eq!(Arc::strong_count(&turns), 1);
}

#[test]
fn dropping_an_unpolled_picture_job_removes_its_registration() {
    let loads = PictureLoads::new();
    let (pending, registration) = loads.register("picture".into(), 1, None).unwrap();
    let job = Abortable::new(
        async move {
            let _pending = pending;
            std::future::pending::<()>().await;
        },
        registration,
    );
    assert_eq!(locked(&loads.pending).len(), 1);
    drop(job);
    assert!(locked(&loads.pending).is_empty());
}

#[tokio::test]
async fn cancelling_before_first_poll_does_not_remove_a_replacement_picture() {
    let mut pictures = Pictures::new();
    let url = "picture".to_owned();
    let (events, _receiver) = tokio::sync::mpsc::unbounded_channel();
    let (pending, registration) = pictures
        .loads
        .register(url.clone(), 1, Some(events.clone()))
        .unwrap();
    let old = Abortable::new(
        async move {
            let _pending = pending;
            panic!("a job cancelled before its first poll must not run");
        },
        registration,
    );
    pictures.cancel(std::slice::from_ref(&url));
    assert!(locked(&pictures.prefetch.queue).urls.is_empty());
    let (replacement, _registration) = pictures
        .loads
        .register(url.clone(), 2, Some(events))
        .unwrap();
    assert!(old.await.is_err());
    assert!(Arc::ptr_eq(
        &locked(&pictures.loads.pending)[&url].batch,
        &replacement.batch,
    ));
    drop(replacement);
    assert!(locked(&pictures.loads.pending).is_empty());
}

#[test]
fn prefetch_deduplicates_queued_active_and_foreground_urls() {
    let loads = PictureLoads::new();
    let prefetch = Prefetch::default();
    let urls: Vec<_> = (0..1000).map(|n| format!("picture-{n}")).collect();
    prefetch.enqueue(&loads, urls.clone());
    prefetch.enqueue(&loads, urls.clone());
    assert_eq!(locked(&prefetch.queue).urls.len(), urls.len());
    assert!(
        locked(&loads.pending).is_empty(),
        "queued URLs are not tasks"
    );

    let mut active = Vec::new();
    for _ in 0..PREFETCH_WORKERS {
        active.push(prefetch.next(&loads).unwrap());
    }
    prefetch.enqueue(&loads, urls.clone());
    assert_eq!(locked(&loads.pending).len(), PREFETCH_WORKERS);
    assert_eq!(
        locked(&prefetch.queue).urls.len(),
        urls.len() - PREFETCH_WORKERS
    );
    assert!(
        active
            .iter()
            .all(|(job, _)| job.batch.load(Ordering::Relaxed) == 0)
    );

    let (events, _receiver) = tokio::sync::mpsc::unbounded_channel();
    // Foreground work takes over a queued URL before any worker gets it.
    let (foreground, _registration) = loads
        .register(urls[PREFETCH_WORKERS].clone(), 1, Some(events))
        .unwrap();
    let (next, _registration) = prefetch.next(&loads).unwrap();
    assert_eq!(next.url, urls[PREFETCH_WORKERS + 1]);
    assert_eq!(foreground.batch.load(Ordering::Relaxed), 1);
    drop((active, foreground, next));
    assert!(locked(&loads.pending).is_empty());
}

#[test]
fn foreground_promotes_active_prefetch_without_a_second_job() {
    let loads = PictureLoads::new();
    let prefetch = Prefetch::default();
    let url = "picture".to_owned();
    prefetch.enqueue(&loads, vec![url.clone()]);
    let (active, _registration) = prefetch.next(&loads).unwrap();
    let (events, _receiver) = tokio::sync::mpsc::unbounded_channel();
    assert!(
        loads
            .register(url.clone(), 7, Some(events.clone()))
            .is_none()
    );
    assert_eq!(active.batch.load(Ordering::Relaxed), 7);
    assert_eq!(locked(&loads.pending).len(), 1);
    assert!(active.events().unwrap().same_channel(&events));

    // More background work must not demote or duplicate this job.
    prefetch.enqueue(&loads, vec![url.clone(), url.clone()]);
    assert!(prefetch.next(&loads).is_none());
    assert!(loads.register(url, 0, None).is_none());
    assert_eq!(active.batch.load(Ordering::Relaxed), 7);
    drop(active);
    assert!(locked(&loads.pending).is_empty());
}

#[tokio::test]
async fn cancelled_promoted_prefetch_requeues_and_can_be_promoted_again() {
    let mut pictures = Pictures::new();
    let url = "https://cdn.discordapp.com/emojis/5.png?size=64".to_owned();
    pictures
        .prefetch
        .enqueue(&pictures.loads, vec![url.clone()]);
    let (obsolete, registration) = pictures.prefetch.next(&pictures.loads).unwrap();
    let (events, mut receiver) = tokio::sync::mpsc::unbounded_channel();
    assert!(
        pictures
            .loads
            .register(url.clone(), 7, Some(events.clone()))
            .is_none()
    );
    assert_eq!(obsolete.batch.load(Ordering::Relaxed), 7);

    pictures.cancel(&[url.clone(), url.clone()]);
    assert!(locked(&pictures.loads.pending).is_empty());
    assert_eq!(locked(&pictures.prefetch.queue).urls.len(), 1);
    assert_eq!(locked(&pictures.prefetch.queue).queued.len(), 1);
    let (warming, _registration) = pictures.prefetch.next(&pictures.loads).unwrap();
    assert_eq!(warming.batch.load(Ordering::Relaxed), 0);
    let warming_cancel = locked(&pictures.loads.pending)[&url].cancel.clone();

    // A repeated cancellation or prefetch intent cannot abort or duplicate
    // the cache-only replacement, even if a worker already picked it up.
    pictures.cancel(&[url.clone(), url.clone()]);
    pictures
        .prefetch
        .enqueue(&pictures.loads, vec![url.clone(), url.clone()]);
    assert!(!warming_cancel.is_aborted());
    assert!(pictures.prefetch.next(&pictures.loads).is_none());
    assert_eq!(locked(&pictures.loads.pending).len(), 1);
    assert!(
        pictures
            .loads
            .register(url.clone(), 8, Some(events.clone()))
            .is_none()
    );
    assert_eq!(warming.batch.load(Ordering::Relaxed), 8);
    assert!(warming.events().unwrap().same_channel(&events));

    // An old decoder or guard finishing after the new promotion must not
    // send an obsolete result or remove the replacement's registration.
    obsolete.show(Picture::default());
    assert!(receiver.try_recv().is_err());
    assert!(obsolete.events().is_none());
    let old = Abortable::new(
        async move {
            let _pending = obsolete;
            panic!("the cancelled job must not run");
        },
        registration,
    );
    assert!(old.await.is_err());
    assert!(Arc::ptr_eq(
        &locked(&pictures.loads.pending)[&url].batch,
        &warming.batch,
    ));
    assert_eq!(locked(&pictures.loads.pending).len(), 1);
    warming.show(Picture::default());
    assert!(
        matches!(receiver.try_recv(), Ok(Event::Media(MediaEvent::Picture { url: shown, .. })) if shown == url)
    );
    drop(warming);
    assert!(locked(&pictures.loads.pending).is_empty());
}

#[test]
fn cancelled_foreground_requeues_prefetch_skipped_while_it_owned_the_url() {
    let mut pictures = Pictures::new();
    let url = "https://cdn.discordapp.com/emojis/6.png?size=64".to_owned();
    pictures
        .prefetch
        .enqueue(&pictures.loads, vec![url.clone()]);
    let (events, mut receiver) = tokio::sync::mpsc::unbounded_channel();
    let (obsolete, _registration) = pictures
        .loads
        .register(url.clone(), 1, Some(events))
        .unwrap();
    assert!(pictures.prefetch.next(&pictures.loads).is_none());
    assert!(locked(&pictures.prefetch.queue).urls.is_empty());
    assert!(locked(&pictures.prefetch.queue).queued.is_empty());
    pictures
        .prefetch
        .enqueue(&pictures.loads, vec![url.clone(), url.clone()]);
    assert!(locked(&pictures.prefetch.queue).urls.is_empty());

    pictures.cancel(&[url.clone(), url.clone()]);
    assert!(locked(&pictures.loads.pending).is_empty());
    assert_eq!(locked(&pictures.prefetch.queue).urls.len(), 1);
    let (warming, _registration) = pictures.prefetch.next(&pictures.loads).unwrap();
    assert_eq!(warming.batch.load(Ordering::Relaxed), 0);
    assert_eq!(locked(&pictures.loads.pending).len(), 1);
    obsolete.show(Picture::default());
    assert!(receiver.try_recv().is_err());
    drop(obsolete);
    assert!(Arc::ptr_eq(
        &locked(&pictures.loads.pending)[&url].batch,
        &warming.batch,
    ));

    let warming_cancel = locked(&pictures.loads.pending)[&url].cancel.clone();
    pictures.cancel(&[url.clone(), url.clone()]);
    pictures
        .prefetch
        .enqueue(&pictures.loads, vec![url.clone(), url]);
    assert!(!warming_cancel.is_aborted());
    assert!(pictures.prefetch.next(&pictures.loads).is_none());
    assert_eq!(locked(&pictures.loads.pending).len(), 1);
    // A worker can finish cache-only: there is no foreground sender to
    // decode for, and completion removes this job rather than its intent
    // being silently lost when the queue first met the foreground job.
    warming.show(Picture::default());
    assert!(receiver.try_recv().is_err());
    assert!(warming.events().is_none());
    drop(warming);
    assert!(locked(&pictures.loads.pending).is_empty());
    assert!(locked(&pictures.prefetch.queue).urls.is_empty());
}

#[test]
fn foreground_arriving_as_prefetch_finishes_gets_a_new_cache_read() {
    let loads = PictureLoads::new();
    let url = "picture".to_owned();
    let (finished, _registration) = loads.register(url.clone(), 0, None).unwrap();
    assert!(finished.events().is_none());
    assert!(locked(&loads.pending).is_empty());

    let (events, _receiver) = tokio::sync::mpsc::unbounded_channel();
    let (foreground, _registration) = loads.register(url.clone(), 1, Some(events)).unwrap();
    drop(finished);
    assert!(Arc::ptr_eq(
        &locked(&loads.pending)[&url].batch,
        &foreground.batch
    ));
    assert!(
        foreground.events().is_some(),
        "foreground was not lost at completion"
    );
    drop(foreground);
    assert!(locked(&loads.pending).is_empty());
}

#[tokio::test]
async fn encoded_buffer_budget_is_separate_from_download_and_decode_slots() {
    assert!(std::hint::black_box(PREFETCH_WORKERS) + 2 <= PARALLEL_DOWNLOADS);
    assert_eq!(PARALLEL_BUFFERS, PARALLEL_DOWNLOADS + PARALLEL_DECODES);
    let loads = PictureLoads::new();
    let batch = Arc::new(AtomicU64::new(1));
    let mut buffers = Vec::new();
    for _ in 0..PARALLEL_BUFFERS {
        buffers.push(loads.buffers.take(&batch).await.unwrap());
    }
    let mut queued = Box::pin(loads.buffers.take(&batch));
    assert!(futures_util::poll!(&mut queued).is_pending());
    assert_eq!(loads.turns.state().free, PARALLEL_DOWNLOADS);
    assert_eq!(loads.decodes.state().free, PARALLEL_DECODES);
    drop(buffers.pop());
    drop(queued.await.unwrap());
    drop(buffers);
    assert_eq!(loads.buffers.state().free, PARALLEL_BUFFERS);
}

#[tokio::test]
async fn download_turns_go_to_the_newest_batch_in_its_order() {
    let turns = Turns::new(1);
    let held = turns
        .take(&Arc::new(AtomicU64::new(0)))
        .await
        .expect("one is free");
    let order = Arc::new(Mutex::new(Vec::new()));
    let mut waits = Vec::new();
    // Two batches: the first of two pictures, the second of three.
    for (n, batch) in [(0, 1), (1, 1), (2, 2), (3, 2), (4, 2)] {
        let (taking, order) = (turns.clone(), order.clone());
        waits.push(tokio::spawn(async move {
            let turn = taking.take(&Arc::new(AtomicU64::new(batch))).await;
            order.lock().unwrap().push(n);
            drop(turn);
        }));
        while turns.state().waiting.len() <= n {
            tokio::task::yield_now().await;
        }
    }
    // One of the newer batch gives up waiting, as a download cancelled does.
    waits[3].abort();
    let _ = (&mut waits[3]).await;
    drop(held);
    for (n, wait) in waits.into_iter().enumerate() {
        if n != 3 {
            wait.await.unwrap();
        }
    }
    assert_eq!(
        *order.lock().unwrap(),
        [2, 4, 0, 1],
        "the newer batch first, each in its order, past the one gone"
    );
    assert_eq!(turns.state().free, 1, "the turn is back");
}

#[tokio::test]
async fn a_wait_moved_to_a_newer_batch_goes_with_it() {
    let turns = Turns::new(1);
    let held = turns
        .take(&Arc::new(AtomicU64::new(0)))
        .await
        .expect("one is free");
    let order = Arc::new(Mutex::new(Vec::new()));
    let batches: Vec<_> = [1, 2, 2]
        .into_iter()
        .map(|batch| Arc::new(AtomicU64::new(batch)))
        .collect();
    let mut waits = Vec::new();
    for (n, batch) in batches.iter().enumerate() {
        let (taking, order, batch) = (turns.clone(), order.clone(), batch.clone());
        waits.push(tokio::spawn(async move {
            let turn = taking.take(&batch).await;
            order.lock().unwrap().push(n);
            drop(turn);
        }));
        while turns.state().waiting.len() <= n {
            tokio::task::yield_now().await;
        }
    }
    // The first, asked for again in a third batch, as a picker that
    // scrolled back to it asks.
    batches[0].store(3, Ordering::Relaxed);
    drop(held);
    for wait in waits {
        wait.await.unwrap();
    }
    assert_eq!(*order.lock().unwrap(), [0, 1, 2]);
}

#[test]
fn picture_downloads_back_off_together() {
    let now = Instant::now();
    let mut backoff = Backoff::default();
    assert_eq!(backoff.until(now), None);
    backoff.failed(now, now);
    let first = backoff.until(now).expect("a wait");
    assert!(first >= now + FIRST_WAIT / 2 && first <= now + FIRST_WAIT);
    // Downloads begun alongside the one that failed leave its wait.
    backoff.failed(now, now + Duration::from_secs(1));
    assert_eq!(backoff.until(now), Some(first));
    // One that fails after the wait doubles it, up to the last.
    backoff.failed(first, first);
    assert_eq!(backoff.wait, FIRST_WAIT * 2);
    for _ in 0..10 {
        let until = backoff.until.unwrap();
        backoff.failed(until, until);
    }
    assert_eq!(backoff.wait, LAST_WAIT);
    backoff.succeeded();
    assert_eq!(backoff.until(now), None);
    assert_eq!(backoff.wait, Duration::ZERO);
}
