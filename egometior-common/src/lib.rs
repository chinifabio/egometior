#![no_std]

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IoKey {
    pub pid: u32,
    pub fd: u32,
}

#[cfg(feature = "user")]
unsafe impl aya::Pod for IoKey {}