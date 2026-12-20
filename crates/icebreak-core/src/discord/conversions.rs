//! The chat types Discord's own types become: a name's style and nameplate,
//! a profile's effect and its frame's layers.

use icebreak_discord::{collectibles, profile, profile_effect};

use crate::chat::{
    EFFECT_PICTURE, EffectLayer, NameStyle, Nameplate, ProfileEffect, ProfileFrameLayer,
};

impl From<collectibles::Style> for NameStyle {
    fn from(style: collectibles::Style) -> Self {
        Self::new(style.font, style.effect, style.colors())
    }
}

impl From<collectibles::Nameplate> for Nameplate {
    fn from(plate: collectibles::Nameplate) -> Self {
        Self {
            picture: plate.picture,
            colors: plate.colors,
        }
    }
}

impl From<&profile_effect::Effect> for ProfileEffect {
    fn from(effect: &profile_effect::Effect) -> Self {
        let marked = |src: &str| format!("{src}{EFFECT_PICTURE}");
        Self {
            sku: effect.sku.clone(),
            still: effect.still.as_deref().map(marked),
            layers: effect
                .layers
                .iter()
                .map(|layer| EffectLayer {
                    src: marked(&layer.src),
                    x: layer.x,
                    y: layer.y,
                    start: layer.start,
                    duration: layer.duration,
                    looped: layer.looped,
                    loop_delay: layer.loop_delay,
                })
                .collect(),
        }
    }
}

impl From<&profile::FrameLayer> for ProfileFrameLayer {
    fn from(layer: &profile::FrameLayer) -> Self {
        Self {
            src: layer.src.clone(),
            kind: layer.kind.clone(),
            anchor: layer.anchor.clone(),
            front: layer.front,
        }
    }
}
