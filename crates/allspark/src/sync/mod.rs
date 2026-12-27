mod local;
mod mspc;
mod oneshot;

pub use local::{local_channel, LocalReceiver, LocalSender};
pub use mspc::{channel, Receiver as MpscReceiver, Sender as MpscSender};
pub use oneshot::{oneshot, Receiver, RecvError, Sender};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SendError<T>(pub T);
