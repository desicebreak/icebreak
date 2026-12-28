//! The formats a capture asks PipeWire for, and what the compositor chose:
//! DMA-BUFs in the modifiers the encoder imports first, shared memory last.
//! See PipeWire's "DMA-BUF sharing" documentation for the negotiation.

use std::io::Cursor;

use pipewire::spa::{
    param::{
        ParamType,
        format::{FormatProperties, MediaSubtype, MediaType},
        video::VideoFormat,
    },
    pod::{
        ChoiceValue, Object, Pod, Property, PropertyFlags, Value, deserialize::PodDeserializer,
        serialize::PodSerializer,
    },
    sys,
    utils::{Choice, ChoiceEnum, ChoiceFlags, Fraction, Id, Rectangle, SpaTypes},
};

use super::colour::{self, Said};
use crate::frame::{
    DRM_FORMAT_ABGR8888, DRM_FORMAT_ABGR2101010, DRM_FORMAT_ARGB8888, DRM_FORMAT_ARGB2101010,
    DRM_FORMAT_NV12, DRM_FORMAT_XBGR8888, DRM_FORMAT_XBGR2101010, DRM_FORMAT_XRGB8888,
    DRM_FORMAT_XRGB2101010, DRM_FORMAT_YUV420, DRM_FORMAT_YUYV,
};

/// The pictures a capture takes: each DRM fourcc with the modifiers its
/// importer reads it in, most wanted first; formats without modifiers come
/// only as shared memory.
#[derive(Clone, Debug, Default)]
pub struct Offer {
    pub formats: Vec<(u32, Vec<u64>)>,
    /// For a camera, the largest picture and how many a second to ask for:
    /// the capture takes one that fits, and calls itself a camera.
    pub camera: Option<(u32, u32, u32)>,
}

/// What the compositor and the capture agreed on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Format {
    pub fourcc: u32,
    pub width: u32,
    pub height: u32,
    /// `None` for shared memory.
    pub modifier: Option<u64>,
    /// What the producer said of its colours.
    pub said: Said,
}

/// What a format the compositor chose needs next.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Chosen {
    /// The modifier is still a choice: the compositor, which allocates the
    /// buffers, fixates it and says again.
    Unfixed,
    /// Settled: ask for buffers of this kind.
    Settled(Format),
}

/// PipeWire's name for a DRM fourcc, and back: the same bytes in memory.
const FORMATS: [(VideoFormat, u32); 11] = [
    (VideoFormat::BGRx, DRM_FORMAT_XRGB8888),
    (VideoFormat::BGRA, DRM_FORMAT_ARGB8888),
    (VideoFormat::RGBx, DRM_FORMAT_XBGR8888),
    (VideoFormat::RGBA, DRM_FORMAT_ABGR8888),
    (VideoFormat::YUY2, DRM_FORMAT_YUYV),
    (VideoFormat::NV12, DRM_FORMAT_NV12),
    (VideoFormat::I420, DRM_FORMAT_YUV420),
    (VideoFormat::xRGB_210LE, DRM_FORMAT_XRGB2101010),
    (VideoFormat::ARGB_210LE, DRM_FORMAT_ARGB2101010),
    (VideoFormat::xBGR_210LE, DRM_FORMAT_XBGR2101010),
    (VideoFormat::ABGR_210LE, DRM_FORMAT_ABGR2101010),
];

fn video_format(fourcc: u32) -> Option<VideoFormat> {
    FORMATS
        .iter()
        .find(|(_, drm)| *drm == fourcc)
        .map(|(format, _)| *format)
}

fn drm_fourcc(format: u32) -> Option<u32> {
    FORMATS
        .iter()
        .find(|(video, _)| video.as_raw() == format)
        .map(|(_, drm)| *drm)
}

fn property(key: FormatProperties, value: Value) -> Property {
    Property {
        key: key.as_raw(),
        flags: PropertyFlags::empty(),
        value,
    }
}

/// One EnumFormat: `fourcc` in these `modifiers`, a choice the capture
/// fixates when there are several, or in shared memory without any.
pub(crate) fn enum_format(fourcc: u32, modifiers: Option<&[u64]>) -> Option<Value> {
    let format = video_format(fourcc)?;
    let mut properties = vec![
        property(
            FormatProperties::MediaType,
            Value::Id(Id(MediaType::Video.as_raw())),
        ),
        property(
            FormatProperties::MediaSubtype,
            Value::Id(Id(MediaSubtype::Raw.as_raw())),
        ),
        property(
            FormatProperties::VideoFormat,
            Value::Id(Id(format.as_raw())),
        ),
    ];
    if let Some(modifiers) = modifiers {
        let (&first, _) = modifiers.split_first()?;
        let (value, flags) = if let [only] = modifiers {
            (Value::Long(*only as i64), PropertyFlags::MANDATORY)
        } else {
            let alternatives = modifiers.iter().map(|&modifier| modifier as i64).collect();
            (
                Value::Choice(ChoiceValue::Long(Choice(
                    ChoiceFlags::empty(),
                    ChoiceEnum::Enum {
                        default: first as i64,
                        alternatives,
                    },
                ))),
                PropertyFlags::MANDATORY | PropertyFlags::DONT_FIXATE,
            )
        };
        properties.push(Property {
            key: FormatProperties::VideoModifier.as_raw(),
            flags,
            value,
        });
    }
    properties.push(property(
        FormatProperties::VideoSize,
        Value::Choice(ChoiceValue::Rectangle(Choice(
            ChoiceFlags::empty(),
            ChoiceEnum::Range {
                default: Rectangle {
                    width: 1920,
                    height: 1080,
                },
                min: Rectangle {
                    width: 1,
                    height: 1,
                },
                max: Rectangle {
                    width: 8192,
                    height: 8192,
                },
            },
        ))),
    ));
    properties.push(property(
        FormatProperties::VideoFramerate,
        Value::Choice(ChoiceValue::Fraction(Choice(
            ChoiceFlags::empty(),
            ChoiceEnum::Range {
                default: Fraction { num: 60, denom: 1 },
                min: Fraction { num: 0, denom: 1 },
                max: Fraction {
                    num: 1000,
                    denom: 1,
                },
            },
        ))),
    ));
    Some(Value::Object(Object {
        type_: SpaTypes::ObjectParamFormat.as_raw(),
        id: ParamType::EnumFormat.as_raw(),
        properties,
    }))
}

pub(crate) fn serialize(value: &Value) -> Vec<u8> {
    PodSerializer::serialize(Cursor::new(Vec::new()), value)
        .expect("a pod in memory")
        .0
        .into_inner()
}

/// Turns serialized pods into what `connect` and `update_params` take.
pub(super) fn pods(bytes: &[Vec<u8>]) -> Vec<&Pod> {
    bytes
        .iter()
        .filter_map(|bytes| Pod::from_bytes(bytes))
        .collect()
}

impl Offer {
    /// The EnumFormats to connect with: every format as a DMA-BUF first,
    /// each in its modifiers, then each 8-bit one in shared memory, which a
    /// compositor takes only when it has no DMA-BUF to give. A 10-bit
    /// format comes twice: asking the producer for its colours, which one
    /// that insists on saying them needs, then not asking.
    pub(super) fn formats(&self) -> Vec<Vec<u8>> {
        if let Some(camera) = self.camera {
            return self.camera_formats(camera);
        }
        let dmabufs = self.formats.iter().flat_map(|(fourcc, modifiers)| {
            let plain = enum_format(*fourcc, Some(modifiers));
            let mut asking = plain.clone().filter(|_| colour::ten_bit(*fourcc));
            if let Some(Value::Object(object)) = &mut asking {
                object.properties.extend(colour::asked());
            }
            asking.into_iter().chain(plain)
        });
        let memory = self
            .formats
            .iter()
            .filter(|(fourcc, _)| !colour::ten_bit(*fourcc))
            .filter_map(|(fourcc, _)| enum_format(*fourcc, None));
        dmabufs
            .chain(memory)
            .map(|value| serialize(&value))
            .collect()
    }

    /// A camera's EnumFormats, in shared memory, from most wanted to least:
    /// between half and all of `width` by `height` at no less than half
    /// `fps`; then smaller or slower; then any size, which the GPU scales
    /// down. PipeWire takes the first a camera can give, in its own order
    /// within each.
    fn camera_formats(&self, (width, height, fps): (u32, u32, u32)) -> Vec<Vec<u8>> {
        let size = |min: (u32, u32), max: (u32, u32)| {
            (
                Rectangle {
                    width: min.0,
                    height: min.1,
                },
                Rectangle {
                    width: max.0,
                    height: max.1,
                },
            )
        };
        let tiers = [
            (
                size((width / 2, height / 2), (width, height)),
                (fps / 2).max(1),
            ),
            (size((1, 1), (width, height)), 1),
            (size((1, 1), (8192, 8192)), 1),
        ];
        let rate = |min| Fraction { num: min, denom: 1 };
        tiers
            .iter()
            .flat_map(|&((min, max), slowest)| {
                self.formats.iter().filter_map(move |(fourcc, _)| {
                    let mut format = enum_format(*fourcc, None)?;
                    let Value::Object(object) = &mut format else {
                        return None;
                    };
                    for property in &mut object.properties {
                        if property.key == FormatProperties::VideoSize.as_raw() {
                            property.value = Value::Choice(ChoiceValue::Rectangle(Choice(
                                ChoiceFlags::empty(),
                                ChoiceEnum::Range {
                                    default: max,
                                    min,
                                    max,
                                },
                            )));
                        } else if property.key == FormatProperties::VideoFramerate.as_raw() {
                            property.value = Value::Choice(ChoiceValue::Fraction(Choice(
                                ChoiceFlags::empty(),
                                ChoiceEnum::Range {
                                    default: rate(fps),
                                    min: rate(slowest),
                                    max: rate(fps * 2),
                                },
                            )));
                        }
                    }
                    Some(serialize(&format))
                })
            })
            .collect()
    }

    /// Reads the Format the compositor chose.
    pub(crate) fn chosen(&self, pod: &Pod) -> Option<Chosen> {
        let (_, Value::Object(object)) =
            PodDeserializer::deserialize_any_from(pod.as_bytes()).ok()?
        else {
            return None;
        };
        let mut format = Format {
            fourcc: 0,
            width: 0,
            height: 0,
            modifier: None,
            said: Said::default(),
        };
        let mut unfixed = false;
        for property in &object.properties {
            match (property.key, &settled(&property.value)) {
                (key, Value::Id(Id(id))) if key == FormatProperties::VideoFormat.as_raw() => {
                    format.fourcc = drm_fourcc(*id)?;
                }
                (key, Value::Rectangle(size)) if key == FormatProperties::VideoSize.as_raw() => {
                    (format.width, format.height) = (size.width, size.height);
                }
                (key, Value::Long(modifier)) if key == FormatProperties::VideoModifier.as_raw() => {
                    format.modifier = Some(*modifier as u64);
                }
                // 0 is SPA's "unknown", which says nothing.
                (key, Value::Id(Id(id)))
                    if key == FormatProperties::VideoTransferFunction.as_raw() =>
                {
                    format.said.transfer = Some(*id).filter(|&id| id != 0);
                }
                (key, Value::Id(Id(id)))
                    if key == FormatProperties::VideoColorPrimaries.as_raw() =>
                {
                    format.said.primaries = Some(*id).filter(|&id| id != 0);
                }
                // Still a choice, though of one value: PipeWire counts the
                // format fixed only once it is a plain value.
                (key, Value::Choice(ChoiceValue::Long(_)))
                    if key == FormatProperties::VideoModifier.as_raw() =>
                {
                    unfixed = true;
                }
                _ => {}
            }
        }
        if format.fourcc == 0 {
            return None;
        }
        if unfixed {
            return Some(Chosen::Unfixed);
        }
        // Only the formats offered come back.
        let (_, wanted) = self
            .formats
            .iter()
            .find(|(fourcc, _)| *fourcc == format.fourcc)?;
        if format
            .modifier
            .is_some_and(|modifier| !wanted.contains(&modifier))
        {
            return None;
        }
        Some(Chosen::Settled(format))
    }
}

/// A choice of one value as that value, as PipeWire gives a settled
/// format's properties.
fn settled(value: &Value) -> Value {
    let Value::Choice(choice) = value else {
        return value.clone();
    };
    match choice {
        ChoiceValue::Id(Choice(_, ChoiceEnum::None(id))) => Value::Id(*id),
        ChoiceValue::Long(Choice(_, ChoiceEnum::None(long))) => Value::Long(*long),
        ChoiceValue::Rectangle(Choice(_, ChoiceEnum::None(size))) => Value::Rectangle(*size),
        _ => value.clone(),
    }
}

/// How many of a capture's buffers the window's preview holds: the picture it
/// shows, which it draws from until the next replaces it, and that next one.
pub const SHOWN: usize = 2;

/// How many buffers a capture asks the compositor for: the window's preview
/// holds up to [`SHOWN`], the encoder the newest, one waits for it, and the
/// compositor draws into another. xdg-desktop-portal-wlr gives two unless
/// asked, and captures nothing while both are held.
pub(crate) const POOL: i32 = 5;

/// The Buffers params for what was settled, most wanted first: [`POOL`] or
/// more, then as many as the compositor gives.
pub(crate) fn buffers(dmabuf: bool) -> [Vec<u8>; 2] {
    let count = Property {
        key: sys::SPA_PARAM_BUFFERS_buffers,
        flags: PropertyFlags::empty(),
        value: Value::Choice(ChoiceValue::Int(Choice(
            ChoiceFlags::empty(),
            ChoiceEnum::Range {
                default: POOL,
                min: POOL,
                max: 32,
            },
        ))),
    };
    [Some(count), None].map(|count| buffers_of(dmabuf, count))
}

/// DMA-BUFs, or shared memory the stream maps, `count` of them.
fn buffers_of(dmabuf: bool, count: Option<Property>) -> Vec<u8> {
    let types = if dmabuf {
        1 << sys::SPA_DATA_DmaBuf
    } else {
        (1 << sys::SPA_DATA_MemFd) | (1 << sys::SPA_DATA_MemPtr)
    };
    serialize(&Value::Object(Object {
        type_: SpaTypes::ObjectParamBuffers.as_raw(),
        id: ParamType::Buffers.as_raw(),
        properties: count
            .into_iter()
            .chain([Property {
                key: sys::SPA_PARAM_BUFFERS_dataType,
                flags: PropertyFlags::empty(),
                value: Value::Choice(ChoiceValue::Int(Choice(
                    ChoiceFlags::empty(),
                    ChoiceEnum::Flags {
                        default: types,
                        flags: vec![types],
                    },
                ))),
            }])
            .collect(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const Y_TILED: u64 = (1 << 56) | 2;

    fn offer() -> Offer {
        Offer {
            formats: vec![(DRM_FORMAT_XRGB8888, vec![Y_TILED, 0])],
            camera: None,
        }
    }

    /// The compositor's answer: `modifiers` as a choice, one fixed, or none.
    fn answer(modifiers: Option<&[u64]>) -> Vec<u8> {
        let Some(Value::Object(mut object)) = enum_format(DRM_FORMAT_XRGB8888, modifiers) else {
            unreachable!()
        };
        for property in &mut object.properties {
            if property.key == FormatProperties::VideoSize.as_raw() {
                property.value = Value::Rectangle(Rectangle {
                    width: 1280,
                    height: 720,
                });
            }
        }
        serialize(&Value::Object(object))
    }

    fn chosen(bytes: &[u8]) -> Option<Chosen> {
        offer().chosen(Pod::from_bytes(bytes).unwrap())
    }

    #[test]
    fn dmabufs_lead_and_shared_memory_follows() {
        let formats = offer().formats();
        assert_eq!(formats.len(), 2);
        assert_eq!(chosen(&formats[0]), Some(Chosen::Unfixed));
        assert!(matches!(
            chosen(&formats[1]),
            Some(Chosen::Settled(Format { modifier: None, .. }))
        ));
    }

    #[test]
    fn waits_for_the_compositor_to_fixate_a_modifier() {
        assert_eq!(chosen(&answer(Some(&[7, 0, 9]))), Some(Chosen::Unfixed));
        assert_eq!(
            chosen(&answer(Some(&[Y_TILED]))),
            Some(Chosen::Settled(Format {
                fourcc: DRM_FORMAT_XRGB8888,
                width: 1280,
                height: 720,
                modifier: Some(Y_TILED),
                said: Said::default(),
            }))
        );
        assert_eq!(chosen(&answer(Some(&[9]))), None, "a modifier not offered");
    }

    #[test]
    fn reads_shared_memory() {
        assert_eq!(
            chosen(&answer(None)),
            Some(Chosen::Settled(Format {
                fourcc: DRM_FORMAT_XRGB8888,
                width: 1280,
                height: 720,
                modifier: None,
                said: Said::default(),
            }))
        );
    }

    /// A 10-bit screen comes as a DMA-BUF only, asked for its colours and
    /// not; a producer that insists on saying them matches the first.
    #[test]
    fn ten_bit_asks_for_colours_and_takes_none() {
        let offer = Offer {
            formats: vec![
                (DRM_FORMAT_XRGB8888, vec![0]),
                (DRM_FORMAT_XRGB2101010, vec![0]),
            ],
            camera: None,
        };
        let formats = offer.formats();
        // Each as a DMA-BUF, the 10-bit twice, then the 8-bit in memory.
        assert_eq!(formats.len(), 4);
        let keys = |bytes: &[u8]| {
            let (_, Value::Object(object)) = PodDeserializer::deserialize_any_from(bytes).unwrap()
            else {
                unreachable!()
            };
            object
                .properties
                .iter()
                .map(|property| property.key)
                .collect::<Vec<_>>()
        };
        let transfer = FormatProperties::VideoTransferFunction.as_raw();
        let said: Vec<_> = formats
            .iter()
            .map(|format| keys(format).contains(&transfer))
            .collect();
        assert_eq!(said, [false, true, false, false]);
        let fixed = offer.chosen(Pod::from_bytes(&formats[2]).unwrap());
        assert!(matches!(
            fixed,
            Some(Chosen::Settled(Format {
                fourcc: DRM_FORMAT_XRGB2101010,
                said: Said {
                    transfer: None,
                    primaries: None,
                },
                ..
            }))
        ));
    }

    /// The size range of each of a camera's EnumFormats, in order.
    #[test]
    fn a_camera_asks_for_its_own_size_first() {
        let offer = Offer {
            formats: vec![(DRM_FORMAT_NV12, vec![]), (DRM_FORMAT_YUYV, vec![])],
            camera: Some((1280, 720, 30)),
        };
        let sizes: Vec<_> = offer
            .formats()
            .iter()
            .map(|bytes| {
                let (_, Value::Object(object)) =
                    PodDeserializer::deserialize_any_from(bytes).unwrap()
                else {
                    unreachable!()
                };
                object
                    .properties
                    .iter()
                    .find_map(|property| match &property.value {
                        Value::Choice(ChoiceValue::Rectangle(Choice(
                            _,
                            ChoiceEnum::Range { min, max, .. },
                        ))) => Some((min.width, max.width)),
                        _ => None,
                    })
                    .unwrap()
            })
            .collect();
        assert_eq!(
            sizes,
            [
                (640, 1280),
                (640, 1280),
                (1, 1280),
                (1, 1280),
                (1, 8192),
                (1, 8192)
            ]
        );
        let chosen = offer.chosen(Pod::from_bytes(&offer.formats()[1]).unwrap());
        assert!(matches!(
            chosen,
            Some(Chosen::Settled(Format {
                fourcc: DRM_FORMAT_YUYV,
                modifier: None,
                ..
            }))
        ));
    }
}
