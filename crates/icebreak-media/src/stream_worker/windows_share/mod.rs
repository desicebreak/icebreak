//! Sharing on Windows x64 with the pictures on the graphics card
//! (`docs/discord/go-live.md`). Its curve and geometry are plain functions,
//! tested on any system; the rest is Windows'.

#[cfg_attr(not(d3d11enc), allow(dead_code, reason = "only the tests use it here"))]
mod curve;

#[cfg(d3d11enc)]
mod capture;
#[cfg(d3d11enc)]
mod convert;
#[cfg(d3d11enc)]
mod frame;
#[cfg(d3d11enc)]
mod screen;
#[cfg(d3d11enc)]
mod share;
#[cfg(d3d11enc)]
pub(super) use share::share_screen;
