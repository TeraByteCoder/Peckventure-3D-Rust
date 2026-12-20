//! GPU Mega-Arena Sub-Allocator (Sodium-Stil):
//! Ein großer Device-Local Buffer für alle Chunk-Vertices / -Indices statt
//! tausender individueller `vkAllocateMemory`-Aufrufe & `vkWaitForFences`-Stalls.

use crate::gfx::vk_ctx::{GpuBuffer, VkContext};
use ash::vk;

#[derive(Clone, Copy, Debug)]
pub struct ArenaAlloc {
    pub offset: u64,
    pub size: u64,
}

#[derive(Clone, Copy, Debug)]
pub enum ArenaKind {
    Vert,
    Idx16,
    Idx32,
}

pub struct GpuArena {
    pub buf: GpuBuffer,
    pub capacity: u64,
    /// Sortierte, nicht überlappende freie Bereiche `(offset, size)`.
    free: Vec<(u64, u64)>,
}

impl GpuArena {
    pub fn new(ctx: &VkContext, capacity: u64, usage: vk::BufferUsageFlags) -> Self {
        let buf = ctx.create_buffer(
            capacity,
            usage | vk::BufferUsageFlags::TRANSFER_DST,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        );
        Self { buf, capacity, free: vec![(0, capacity)] }
    }

    pub fn alloc(&mut self, size: u64, align: u64) -> Option<ArenaAlloc> {
        let size = size.max(align);
        let mask = align - 1;
        for i in 0..self.free.len() {
            let (start, len) = self.free[i];
            let aligned = (start + mask) & !mask;
            let pad = aligned - start;
            if pad + size <= len {
                let end = start + len;
                let alloc_end = aligned + size;
                if pad == 0 && alloc_end == end {
                    self.free.remove(i);
                } else if pad == 0 {
                    self.free[i] = (alloc_end, end - alloc_end);
                } else if alloc_end == end {
                    self.free[i] = (start, pad);
                } else {
                    self.free[i] = (start, pad);
                    self.free.insert(i + 1, (alloc_end, end - alloc_end));
                }
                return Some(ArenaAlloc { offset: aligned, size });
            }
        }
        None
    }

    pub fn free(&mut self, a: ArenaAlloc) {
        if a.size == 0 {
            return;
        }
        let pos = self.free.partition_point(|&(s, _)| s < a.offset);
        self.free.insert(pos, (a.offset, a.size));
        // Rechts verschmelzen
        if pos + 1 < self.free.len() && self.free[pos].0 + self.free[pos].1 == self.free[pos + 1].0 {
            self.free[pos].1 += self.free[pos + 1].1;
            self.free.remove(pos + 1);
        }
        // Links verschmelzen
        if pos > 0 && self.free[pos - 1].0 + self.free[pos - 1].1 == self.free[pos].0 {
            self.free[pos - 1].1 += self.free[pos].1;
            self.free.remove(pos);
        }
    }

    pub fn reset(&mut self) {
        self.free.clear();
        self.free.push((0, self.capacity));
    }

    pub unsafe fn destroy(&self, dev: &ash::Device) {
        self.buf.destroy(dev);
    }
}

#[derive(Clone, Copy)]
pub struct PendingCopy {
    pub kind: ArenaKind,
    pub src_offset: u64,
    pub dst_offset: u64,
    pub size: u64,
}
