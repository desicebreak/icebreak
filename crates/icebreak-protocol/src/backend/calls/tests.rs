use icebreak_model::voice::Phase;

use super::*;

/// The calls of rooms named with `prefix`.
struct Calls(&'static str);

impl CallProvider for Calls {
    fn owns(&self, room: &str) -> bool {
        room.starts_with(self.0)
    }

    fn call<'a>(
        &'a self,
        _: &'a str,
        _: CallContext<'a>,
    ) -> LocalBoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async { Ok(()) })
    }
}

/// A voice thread that does nothing: its commands, and its state to set.
fn thread() -> (
    VoiceHandle,
    mpsc::UnboundedReceiver<Command>,
    watch::Sender<State>,
) {
    let (commands, received) = mpsc::unbounded_channel();
    let states = watch::Sender::new(State::default());
    (
        VoiceHandle::new(commands, states.subscribe()),
        received,
        states,
    )
}

fn in_call(room: &str) -> State {
    State {
        phase: Phase::Connected,
        room: Some(room.into()),
        ..Default::default()
    }
}

#[test]
fn an_offer_leaves_only_its_own_account_s_call() {
    let (voice, mut commands, states) = thread();
    let calls = CallRegistry::default();
    let mut offer = CallOffer::new(voice, calls.clone());
    offer.offer(Arc::new(Calls("a:")));
    assert!(calls.owner("a:1").is_some());

    states.send_replace(in_call("b:1"));
    assert!(!offer.in_call());
    offer.leave();
    assert!(commands.try_recv().is_err());

    states.send_replace(in_call("a:1"));
    assert!(offer.in_call());
    offer.leave();
    assert!(matches!(commands.try_recv(), Ok(Command::Leave)));
}

#[test]
fn a_dropped_offer_withdraws_its_calls_and_leaves_the_others() {
    let (voice, _commands, _states) = thread();
    let calls = CallRegistry::default();
    let mut other = CallOffer::new(voice.clone(), calls.clone());
    other.offer(Arc::new(Calls("b:")));
    let mut offer = CallOffer::new(voice, calls.clone());
    offer.offer(Arc::new(Calls("a:")));
    offer.offer(Arc::new(Calls("a:")));
    assert_eq!(calls.providers().len(), 2);
    drop(offer);
    assert!(calls.owner("a:1").is_none());
    assert!(calls.owner("b:1").is_some());
}

#[test]
fn withdrawing_leaves_the_call_and_waits_for_the_thread_to_let_go() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    runtime.block_on(withdraw());
}

async fn withdraw() {
    let (voice, mut commands, states) = thread();
    let calls = CallRegistry::default();
    let mut offer = CallOffer::new(voice, calls.clone());
    offer.offer(Arc::new(Calls("a:")));
    states.send_replace(in_call("a:1"));
    // The thread holds the provider through its call until it's left.
    let held = calls.owner("a:1").unwrap();
    let thread = tokio::spawn(async move {
        assert!(matches!(commands.recv().await, Some(Command::Leave)));
        tokio::time::sleep(Duration::from_millis(50)).await;
        states.send_replace(State::default());
        drop(held);
    });
    tokio::time::timeout(Duration::from_secs(2), offer.withdraw())
        .await
        .expect("withdrawing ends once the call is left");
    assert!(calls.providers().is_empty());
    thread.await.unwrap();
}
