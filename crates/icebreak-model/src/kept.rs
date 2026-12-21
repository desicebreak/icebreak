//! A picture the network's cache keeps on disk, which an animation reads its
//! frames from rather than holding its bytes: what a reader needs of one,
//! whatever the cache does to the file (Discord's seals some in encryption).

use std::{
    fmt::Debug,
    io::{Read, Seek},
    path::Path,
};

/// A kept picture as it's read.
pub trait KeptRead: Read + Seek + Send {
    /// How long the picture is, without any encryption.
    fn length(&self) -> Option<u64>;
}

/// A picture kept on disk.
pub trait KeptFile: Debug + Send + Sync {
    /// Where it is; two kept pictures are the same when these are.
    fn file(&self) -> &Path;

    /// How long the picture is, without any encryption.
    fn length(&self) -> Option<u64>;

    /// The picture, read as it's needed, from wherever it seeks.
    fn open(&self) -> std::io::Result<Box<dyn KeptRead>>;
}

impl PartialEq for dyn KeptFile {
    fn eq(&self, other: &Self) -> bool {
        self.file() == other.file()
    }
}

impl Eq for dyn KeptFile {}
