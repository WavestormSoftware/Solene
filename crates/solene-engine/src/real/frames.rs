//! Page memory that comes beside a `FrameReady` message: checks its shape and
//! takes ownership of it.
use super::lock_or_recover;
use crate::memory_handle::{BorrowedFd, OwnedFd};
use crate::{CpuFrame, DmaBufFrame, FrameData};
use std::sync::Mutex;

pub(super) const MAX_POOLED_BUFFERS: usize = 4;
/// Covers 4K 32-bit frames (about 33 MiB) without keeping the memory of one
/// very large window.
pub(super) const MAX_POOLED_BUFFER_BYTES: usize = 40 * 1024 * 1024;
const MAX_PLANES: usize = 4;

#[derive(Default)]
pub(super) struct CpuBufferPool {
    pub(super) buffers: Mutex<Vec<Vec<u8>>>,
}

impl CpuBufferPool {
    pub(super) fn take(&self, min_len: usize) -> Vec<u8> {
        let mut pool = lock_or_recover(&self.buffers);
        if let Some((index, _)) = pool
            .iter()
            .enumerate()
            .filter(|(_, buffer)| buffer.capacity() >= min_len)
            .min_by_key(|(_, buffer)| buffer.capacity())
        {
            return pool.swap_remove(index);
        }
        let mut buffer = pool.pop().unwrap_or_default();
        buffer.reserve(min_len);
        buffer
    }

    pub(super) fn recycle(&self, mut buffer: Vec<u8>) {
        let capacity = buffer.capacity();
        if capacity == 0 || capacity > MAX_POOLED_BUFFER_BYTES {
            return;
        }
        buffer.clear();
        let mut pool = lock_or_recover(&self.buffers);
        if pool.len() < MAX_POOLED_BUFFERS {
            pool.push(buffer);
        }
    }
}

/// Moves the page's memory into `frame`. `None` when the frame can't be used;
/// it must then be given back to the engine.
pub(super) fn attach(
    frame: &mut FrameData,
    fds: &[BorrowedFd<'_>],
    pixels: &[u8],
    pool: &CpuBufferPool,
) -> Option<()> {
    match frame {
        FrameData::Cpu(frame) => attach_pixels(frame, pixels, pool),
        FrameData::DmaBuf(frame) => attach_objects(frame, fds),
    }
}

/// The one copy of a CPU frame. Drops the padding a store keeps at the end of
/// each row after a resize, so the renderer gets one tight block.
fn attach_pixels(frame: &mut CpuFrame, pixels: &[u8], pool: &CpuBufferPool) -> Option<()> {
    if frame.width == 0 || frame.height == 0 {
        return None;
    }
    let row = usize::try_from(frame.width).ok()?.checked_mul(4)?;
    let stride = usize::try_from(frame.stride).ok()?;
    let height = usize::try_from(frame.height).ok()?;
    if stride < row {
        return None;
    }
    let source = pixels.get(..stride.checked_mul(height)?)?;
    let tight_stride = u32::try_from(row).ok()?;

    let mut tight = pool.take(row * height);
    if stride == row {
        tight.extend_from_slice(source);
    } else {
        for line in source.chunks_exact(stride) {
            tight.extend_from_slice(&line[..row]);
        }
    }
    frame.stride = tight_stride;
    frame.pixels = tight;
    Some(())
}

fn attach_objects(frame: &mut DmaBufFrame, fds: &[BorrowedFd<'_>]) -> Option<()> {
    let painted = 1..=frame.width;
    let painted_rows = 1..=frame.height;
    if !painted.contains(&frame.painted_width)
        || !painted_rows.contains(&frame.painted_height)
        || !(1..=MAX_PLANES).contains(&fds.len())
        || !(1..=MAX_PLANES).contains(&frame.planes.len())
        || frame
            .planes
            .iter()
            .any(|plane| usize::try_from(plane.object_index).map_or(true, |i| i >= fds.len()))
    {
        return None;
    }
    frame.objects = fds
        .iter()
        .map(BorrowedFd::try_clone_to_owned)
        .collect::<Result<Vec<OwnedFd>, _>>()
        .ok()?;
    Some(())
}
