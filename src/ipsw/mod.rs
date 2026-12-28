//! Client for the public [ipsw.me](https://ipsw.me) v4 API.

mod client;
mod error;
mod models;
mod systems;

pub use client::{Client, is_model_number};
pub use error::{Error, Result};
pub use models::{
    Board, Device, DeviceFirmwares, Firmware, FirmwareKind, ITunes, Release, ReleaseDay,
};
