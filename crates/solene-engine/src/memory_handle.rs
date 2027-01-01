//! The descriptors of a dma-buf frame. Only Linux has those; the types have no
//! values elsewhere, so the same frame code compiles on every system.
#[cfg(unix)]
pub use std::os::fd::OwnedFd;

#[cfg(all(unix, feature = "real"))]
pub use std::os::fd::BorrowedFd;

#[cfg(not(unix))]
#[derive(Debug)]
pub enum OwnedFd {}

#[cfg(all(not(unix), feature = "real"))]
#[derive(Debug)]
pub struct BorrowedFd<'a> {
    never: std::convert::Infallible,
    _borrowed: std::marker::PhantomData<&'a ()>,
}

#[cfg(all(not(unix), feature = "real"))]
impl BorrowedFd<'_> {
    pub fn try_clone_to_owned(&self) -> std::io::Result<OwnedFd> {
        match self.never {}
    }
}
