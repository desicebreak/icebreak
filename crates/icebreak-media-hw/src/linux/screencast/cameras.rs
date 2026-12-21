//! The cameras PipeWire has: each node that films video for apps, as the
//! session manager makes one for each V4L2 or libcamera device. Icebreak
//! isn't sandboxed, so it asks the user's PipeWire rather than the camera
//! portal, which would hand it a remote with only the same nodes.

use std::{cell::RefCell, rc::Rc};

use anyhow::{Context as _, Result};
use pipewire::{
    self as pw, context::ContextRc, core::PW_ID_CORE, main_loop::MainLoopRc, types::ObjectType,
};

/// A camera PipeWire has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Camera {
    /// Its node's name, which stays the same across restarts and plugging
    /// it in again, unlike the node's number.
    pub id: String,
    /// What the session manager calls it, for people.
    pub name: String,
    /// Its node now.
    pub node: u32,
}

/// The cameras PipeWire has now, in the order it lists them.
pub fn cameras() -> Result<Vec<Camera>> {
    super::load()?;
    pw::init();
    let main_loop = MainLoopRc::new(None).context("PipeWire's loop")?;
    let context = ContextRc::new(&main_loop, None).context("PipeWire's context")?;
    let core = context
        .connect_rc(None)
        .context("no PipeWire to list cameras from")?;
    let registry = core.get_registry_rc()?;
    let found = Rc::new(RefCell::new(Vec::new()));
    let _globals = registry
        .add_listener_local()
        .global({
            let found = found.clone();
            move |global| {
                if global.type_ != ObjectType::Node {
                    return;
                }
                let Some(props) = global.props else {
                    return;
                };
                if props.get("media.class") != Some("Video/Source")
                    || props.get("media.role") != Some("Camera")
                {
                    return;
                }
                let Some(id) = props.get("node.name") else {
                    return;
                };
                let name = props
                    .get("node.description")
                    .or_else(|| props.get("node.nick"))
                    .unwrap_or(id);
                found.borrow_mut().push(Camera {
                    id: id.to_owned(),
                    name: name.to_owned(),
                    node: global.id,
                });
            }
        })
        .register();
    // Every global is announced before the answer to this.
    let pending = core.sync(0)?;
    let _done = core
        .add_listener_local()
        .done({
            let main_loop = main_loop.clone();
            move |id, seq| {
                if id == PW_ID_CORE && seq == pending {
                    main_loop.quit();
                }
            }
        })
        .register();
    main_loop.run();
    Ok(found.take())
}
