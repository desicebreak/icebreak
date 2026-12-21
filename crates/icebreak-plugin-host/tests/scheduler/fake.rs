use super::*;

/// The runtime, replaced by something that only remembers.
pub(super) struct Fake {
    pub(super) calls: Arc<FakeLog>,
}

impl Backend for Fake {
    /// The fake writes every optional export unless a test says otherwise, so
    /// one that hands it an input exercises the call rather than the skip.
    fn has_export(&self, _plugin: &PluginId, _export: &str) -> bool {
        !*lock(&self.calls.no_optional_exports)
    }

    fn load(&self, spec: LoadSpec) -> Result<(), Fault> {
        self.calls.enter(format!("load:{}", spec.plugin))
    }

    fn unload(&self, plugin: &PluginId) {
        self.calls.note(format!("unload:{plugin}"));
    }

    fn activate(&self, plugin: &PluginId) -> Result<Option<String>, Fault> {
        self.calls.enter(format!("activate:{plugin}"))?;
        Ok(None)
    }

    fn deactivate(&self, plugin: &PluginId) -> Result<Option<String>, Fault> {
        self.calls.enter(format!("deactivate:{plugin}"))?;
        Ok(None)
    }

    fn event(&self, plugin: &PluginId, events: &Events) -> Result<(), Fault> {
        let label = events
            .envelopes()
            .first()
            .map(|event| event.payload["label"].as_str().unwrap_or("?").to_owned())
            .unwrap_or_else(|| "none".to_owned());
        self.calls.enter(format!("event:{plugin}:{label}"))
    }

    fn invoke(
        &self,
        plugin: &PluginId,
        function: &str,
        args: &[u8],
    ) -> Result<Option<Vec<u8>>, Fault> {
        self.calls.enter(format!("invoke:{plugin}:{function}"))?;
        Ok(Some(args.to_vec()))
    }

    fn hook(&self, plugin: &PluginId, request: &HookRequest) -> Result<HookOutcome, Fault> {
        self.calls.enter(format!("hook:{plugin}"))?;
        let _ = request;
        let scripted = lock(&self.calls.hook_outcomes)
            .iter()
            .find(|(named, _)| named == plugin)
            .map(|(_, outcome)| outcome.clone());
        Ok(scripted.unwrap_or(HookOutcome::Unchanged))
    }

    fn command(
        &self,
        plugin: &PluginId,
        command: &CommandInvocation,
    ) -> Result<CommandOutcome, Fault> {
        self.calls
            .enter(format!("command:{plugin}:{}", command.name))?;
        Ok(CommandOutcome::None)
    }

    fn answer(&self, plugin: &PluginId, results: &[CallResult]) -> Result<(), Fault> {
        let calls: Vec<String> = results
            .iter()
            .map(|result| result.call.to_string())
            .collect();
        self.calls
            .enter(format!("answer:{plugin}:{}", calls.join(",")))
    }

    fn evict(&self, plugin: &PluginId) {
        let call = format!("evict:{plugin}");
        self.calls.note(call.clone());
        self.calls.hold_drop(&call);
    }

    fn memory_pages(&self, _plugin: &PluginId) -> Option<u32> {
        None
    }

    fn cancel_handle(&self, plugin: &PluginId) -> Option<CancelToken> {
        let plugin = plugin.clone();
        let calls = Arc::clone(&self.calls);
        Some(Arc::new(move || calls.note(format!("cancel:{plugin}"))))
    }

    fn set_wait_sink(&self, waits: Waits) {
        *lock(&self.calls.waits) = Some(waits);
    }
}

/// A reader that never returns, so the pipe's only signal is the scheduler's.
pub(super) struct Silent;

impl io::Read for Silent {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        loop {
            thread::park();
        }
    }
}

/// The helper is disposable: with nothing left to run it says so, and a fresh
/// one starts on the next activation.
///
/// The last instance's unload is itself a task holding that plugin busily, so
/// the notice has to be given after the worker lets go, not from inside it.
#[test]
pub(super) fn the_helper_finishes_once_the_last_instance_is_gone() {
    let pipe = Pipe::new(Silent, io::sink()).expect("the pipe starts");
    let fake = Arc::new(FakeLog::default());
    let scheduler = Scheduler::start(
        Fake {
            calls: Arc::clone(&fake),
        },
        pipe.outbox(),
        pipe.waker(),
        config(1),
    )
    .expect("the workers start");

    let plugin = plugin("last");
    scheduler.send(Message::Load {
        spec: LoadSpec {
            plugin: plugin.clone(),
            entry: PathBuf::from("/dev/null"),
            memory_pages: 256,
            state: None,
            hooks: false,
        },
    });
    scheduler.send(Message::Activate {
        id: 1,
        plugin: plugin.clone(),
        load: None,
    });
    let mut waited = Instant::now();
    while !lock(&fake.calls)
        .iter()
        .any(|entry| entry.call == "activate:com.example.last")
    {
        assert!(waited.elapsed() < PATIENCE, "the plugin never activated");
        thread::sleep(Duration::from_millis(10));
        waited = Instant::now();
    }
    scheduler.send(Message::Unload { plugin });

    let (sent, arrived) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let _ = sent.send(pipe.recv());
    });
    match arrived.recv_timeout(PATIENCE) {
        Ok(Signal::Finished) => {}
        Ok(_) => panic!("the helper kept a reason to live after its last instance"),
        Err(_) => panic!("the helper never said it was finished"),
    }
}

/// A background call must not hold the path an interactive send needs.
///
/// The two lanes are only real if the runtime lets two plugins run at once: a
/// locked backend, one call at a time, turns them into one queue whatever the
/// mailboxes say. Two calls of 200 ms each are 400 ms serialised and 200 ms
/// overlapped; the margin is wide enough for a busy machine and narrow enough to
/// fail if the lock comes back.
#[test]
pub(super) fn a_background_call_does_not_hold_an_interactive_send() {
    let harness = Harness::new(config(2));
    let a = plugin("a");
    let b = plugin("b");
    harness.load(&a, 256);
    harness.load(&b, 256);
    harness.live(&a, 101);
    harness.live(&b, 102);
    harness.sleep(Duration::from_millis(200));

    let started = Instant::now();
    harness.send(Message::Event {
        id: 1,
        plugin: a,
        events: Events::new(&[event("e1")], &[]),
    });
    harness.send(Message::Command {
        id: 2,
        plugin: b,
        command: command("cmd"),
    });
    harness.wait_replies(2);
    let took = started.elapsed();

    assert!(
        took < Duration::from_millis(350),
        "the send waited for the event, which serialises the lanes: {took:?}"
    );
}

#[test]
pub(super) fn what_a_person_clicked_reaches_the_plugin_that_drew_it() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    harness.load(&a, 256);
    harness.live(&a, 101);

    harness.send(Message::Input {
        id: 0,
        plugin: a,
        input: icebreak_plugin_api::message::InputEvent::Menu {
            action: "wave".to_owned(),
            target: "person-1".to_owned(),
            room: None,
            emoji: None,
        },
    });

    // The export is the plugin's own, like a decoration's: only the helper has
    // the instance. Nothing is answered, so this is the whole of it.
    harness.wait_log("invoke:com.example.a:ib_input");
}

#[test]
pub(super) fn a_plugin_that_didnt_write_ib_input_is_not_called_for_one() {
    let harness = Harness::new(config(1));
    let a = plugin("a");
    harness.load(&a, 256);
    harness.live(&a, 101);
    // A module that exports only the five required ones. Calling an export it
    // doesn't have answers a fault the runtime can't tell from a trap, and
    // discarding a good instance over a click it chose not to hear would be
    // wrong.
    harness.writes_no_optional_exports();

    harness.send(Message::Input {
        id: 0,
        plugin: a.clone(),
        input: icebreak_plugin_api::message::InputEvent::Dismissed {
            slot: "toast".to_owned(),
        },
    });

    // Something that is always called sorts before the assertion, so this is a
    // wait on the scheduler having run the input's job rather than a sleep.
    harness.send(Message::Kick {
        plugin: a,
        timer: None,
    });
    harness.wait_log("activate:com.example.a");
    assert!(
        !harness.saw_log("invoke:com.example.a:ib_input"),
        "a plugin without the export is not called: {:?}",
        harness.log()
    );
}

#[test]
pub(super) fn plugin_call_refuses_the_exports_the_host_drives() {
    use icebreak_plugin_host::scheduler::callable;
    for function in [
        "ib_event",
        "ib_activate",
        "ib_deactivate",
        "_start",
        "_initialize",
        "",
    ] {
        assert!(!callable(function), "{function}");
    }
    for function in ["lookup", "emoji_for", "call"] {
        assert!(callable(function), "{function}");
    }
}

/// An upload chain: the first plugin to say `hold` is the holder, and a later
/// plugin can't let the hold go. A later plugin that stops the upload outright
/// is the one named for it, so the parent shows whose reason stopped it.
#[test]
pub(super) fn a_block_after_a_hold_is_named_after_the_plugin_that_blocked() {
    use icebreak_plugin_api::hook::AttachmentPending;
    let harness = Harness::new(config(1));
    let holder = plugin("holder");
    let keeper = plugin("keeper");
    let blocker = plugin("blocker");
    for plugin in [&holder, &keeper, &blocker] {
        harness.load(plugin, 256);
    }
    let attachment = |hold: bool| AttachmentPending {
        room: "room-1".into(),
        name: "photo.png".into(),
        bytes: 1024,
        content_type: None,
        upload: 7,
        hold,
    };
    harness.hook_answer(
        &holder,
        HookOutcome::Changed(HookSubject::Attachment(attachment(true))),
    );
    // The keeper answers with the hold cleared: it can't take another's back.
    harness.hook_answer(
        &keeper,
        HookOutcome::Changed(HookSubject::Attachment(attachment(false))),
    );
    harness.send(Message::Hook {
        blockers: vec![],
        id: 1,
        chain: vec![holder.clone(), keeper],
        request: HookRequest {
            hook: HookKind::AttachmentPreUpload,
            subject: HookSubject::Attachment(attachment(false)),
        },
    });
    let reports = harness.wait_until(|reports| {
        reports
            .iter()
            .any(|report| matches!(report, FromHelper::HookDone { .. }))
    });
    let done = reports
        .iter()
        .find_map(|report| match report {
            FromHelper::HookDone { outcome, by, .. } => Some((outcome.clone(), by.clone())),
            _ => None,
        })
        .expect("the chain answers");
    assert_eq!(done.1.as_ref(), Some(&holder), "the hold is the holder's");
    match done.0 {
        HookOutcome::Changed(HookSubject::Attachment(subject)) => {
            assert!(
                subject.hold,
                "a later plugin can't let go of another's hold"
            );
        }
        other => panic!("a changed attachment, not {other:?}"),
    }

    harness.hook_answer(
        &blocker,
        HookOutcome::Block {
            reason: "not that file".into(),
        },
    );
    harness.send(Message::Hook {
        blockers: vec![],
        id: 2,
        chain: vec![holder, blocker.clone()],
        request: HookRequest {
            hook: HookKind::AttachmentPreUpload,
            subject: HookSubject::Attachment(attachment(false)),
        },
    });
    let reports = harness.wait_until(|reports| {
        reports
            .iter()
            .filter(|report| matches!(report, FromHelper::HookDone { .. }))
            .count()
            >= 2
    });
    let second = reports
        .iter()
        .filter_map(|report| match report {
            FromHelper::HookDone { outcome, by, .. } => Some((outcome.clone(), by.clone())),
            _ => None,
        })
        .nth(1)
        .expect("the second chain answers");
    assert!(
        matches!(second.0, HookOutcome::Block { .. }),
        "the blocker stopped it: {:?}",
        second.0
    );
    assert_eq!(
        second.1.as_ref(),
        Some(&blocker),
        "a block is named after the plugin that said it, not the holder"
    );
    harness.finish();
}
