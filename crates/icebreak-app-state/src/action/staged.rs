//! Writing on the files that wait to go with a message.

/// Whose next message a staged file waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StagedIn {
    /// The selected room's, or its new post's.
    Channel,
    /// The thread's beside the channel.
    Aside,
    /// The New Thread form's first message.
    First,
}

/// What to write on a staged file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StagedEdit {
    /// The name it's sent under. An empty one is the file's own again.
    Name(String),
    /// Its alt text, where the network keeps one.
    Description(String),
}
