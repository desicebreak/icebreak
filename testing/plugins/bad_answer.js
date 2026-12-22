// A plugin that answers nonsense where a HookOutcome goes: its own question.
// The helper counts that as FaultKind::BadAnswer and fails open, so the message
// goes out as it was and the rest of the chain still runs.
icebreak.register({
    activate() {},
    deactivate() {},
    event() {},
    hook: request => request,
    command() {},
    decorate() {},
});
