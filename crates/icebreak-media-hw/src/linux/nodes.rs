//! The machine's GPUs as DRM render nodes, and the libva driver for each.

use std::path::{Path, PathBuf};

/// One GPU's render node.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RenderNode {
    /// Such as `/dev/dri/renderD128`.
    pub path: PathBuf,
    /// Its kernel driver, such as `i915` or `amdgpu`; empty when unknown.
    pub kernel: String,
}

impl RenderNode {
    /// The node at `path`, with its kernel driver read from sysfs.
    pub fn at(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let kernel = path
            .file_name()
            .and_then(|name| {
                std::fs::read_link(Path::new("/sys/class/drm").join(name).join("device/driver"))
                    .ok()
            })
            .and_then(|target| {
                target
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .unwrap_or_default();
        Self { path, kernel }
    }

    /// The libva driver that reaches this GPU, best first; none for a
    /// kernel driver libva has nothing for.
    pub fn va_driver(&self) -> Option<&'static str> {
        va_driver(&self.kernel)
    }

    /// Such as `renderD128 (iHD)`, as logs and the call's details name it.
    pub fn label(&self) -> String {
        let name = self
            .path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        match self.va_driver() {
            Some(driver) => format!("{name} ({driver})"),
            None if self.kernel.is_empty() => name,
            None => format!("{name} ({})", self.kernel),
        }
    }
}

/// Every render node, in order.
pub fn render_nodes() -> Vec<RenderNode> {
    let mut nodes: Vec<RenderNode> = std::fs::read_dir("/dev/dri")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("renderD"))
        .map(|entry| RenderNode::at(entry.path()))
        .collect();
    nodes.sort_by(|a, b| a.path.cmp(&b.path));
    nodes
}

/// The libva driver for GPUs of `kernel` driver. Icebreak names it itself
/// rather than leaving it to `LIBVA_DRIVER_NAME`, which NixOS and others set
/// to `nvidia` for browsers and which then fails every other GPU.
pub fn va_driver(kernel: &str) -> Option<&'static str> {
    Some(match kernel {
        "i915" | "xe" => "iHD",
        "amdgpu" => "radeonsi",
        "radeon" => "r600",
        "nouveau" => "nouveau",
        // elFarto's nvidia-vaapi-driver: NVDEC behind VA-API, decode only.
        "nvidia" | "nvidia-drm" => "nvidia",
        "virtio_gpu" | "virtio-pci" => "virtio_gpu",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_driver_for_each_gpu() {
        assert_eq!(va_driver("i915"), Some("iHD"));
        assert_eq!(va_driver("xe"), Some("iHD"));
        assert_eq!(va_driver("amdgpu"), Some("radeonsi"));
        assert_eq!(va_driver("nvidia"), Some("nvidia"));
        assert_eq!(va_driver("simpledrm"), None);
        let node = RenderNode {
            path: "/dev/dri/renderD128".into(),
            kernel: "i915".into(),
        };
        assert_eq!(node.label(), "renderD128 (iHD)");
        let unknown = RenderNode {
            path: "/dev/dri/renderD130".into(),
            kernel: String::new(),
        };
        assert_eq!(unknown.label(), "renderD130");
    }

    /// Whatever the machine has, each node is a renderD file.
    #[test]
    fn lists_the_render_nodes() {
        for node in render_nodes() {
            let name = node
                .path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned();
            assert!(name.starts_with("renderD"), "{name}");
        }
    }
}
