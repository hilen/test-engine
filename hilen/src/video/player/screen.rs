//! What a player has on screen: the picture of the frame that shows, and in
//! a blend the 2 pictures of it and their mix.

use std::sync::Arc;

use crate::{
    deps::refs::Weak,
    gm::{LossyConvert, flat::Size},
    image::Image,
    ui::ImageMode,
    video::{
        blend::Blender,
        decoder::{Planes, VideoFrame},
        nv12::Nv12Target,
        source::BlendSpan,
    },
};

/// The blend on screen as it was drawn last.
struct Mix {
    span: BlendSpan,
    part: f32,
    view: Size,
    mode: ImageMode,
}

pub(super) struct Screen {
    key:     String,
    target:  Option<Nv12Target>,
    /// The picture that comes in over `target`.
    over:    Option<Nv12Target>,
    blender: Option<Blender>,
    mix:     Option<Mix>,
    view:    Size,
    mode:    ImageMode,
}

/// The target of these planes with the planes in it, `old` when it fits.
fn upload(old: Option<Nv12Target>, key: &str, planes: &Arc<Planes>) -> Nv12Target {
    let target = old
        .filter(|target| target.fits(planes))
        .unwrap_or_else(|| Nv12Target::new(key, Size::new(planes.width, planes.height), planes.ten_bit));
    target.show(planes);
    target
}

impl Screen {
    pub(super) fn new(key: String) -> Self {
        Self {
            key,
            target: None,
            over: None,
            blender: None,
            mix: None,
            view: Size::default(),
            mode: ImageMode::default(),
        }
    }

    pub(super) fn key(&self) -> &str {
        &self.key
    }

    /// Makes the target of the first frame, once the size of the source is
    /// known.
    pub(super) fn prepare(&mut self, size: Size<u32>) {
        self.target = Some(Nv12Target::new(&self.key, size, false));
    }

    pub(super) fn size(&self) -> Size<u32> {
        match (&self.mix, &self.blender, &self.target) {
            (Some(_), Some(blender), _) => blender.size(),
            (_, _, Some(target)) => target.size(),
            _ => Size::default(),
        }
    }

    pub(super) fn set_view(&mut self, view: Size, mode: ImageMode) {
        self.view = view;
        self.mode = mode;
    }

    /// Uploads the frame and returns the image it lands in. `seconds` is
    /// where the video is, it says how far a blend is.
    pub(super) fn show(&mut self, frame: &VideoFrame, seconds: f64) -> Weak<Image> {
        let target = upload(self.target.take(), &self.key, &frame.planes);
        let image = target.image();
        self.target = Some(target);
        let Some(blend) = &frame.blend else {
            self.mix = None;
            return image;
        };
        self.over = Some(upload(
            self.over.take(),
            &format!("{}-over", self.key),
            &blend.over,
        ));
        self.draw_mix(blend.span, blend.span.part(seconds).lossy_convert())
            .unwrap_or(image)
    }

    /// The image of the blend on screen when it is further by now, or when
    /// the view has another size. A blend follows the clock and not the
    /// frames, so it is smooth between 2 clips with few pictures a second.
    pub(super) fn follow(&mut self, seconds: f64) -> Option<Weak<Image>> {
        let mix = self.mix.as_ref()?;
        let part: f32 = mix.span.part(seconds).lossy_convert();
        if (part - mix.part).abs() < f32::EPSILON && mix.view == self.view && mix.mode == self.mode {
            return None;
        }
        self.draw_mix(mix.span, part)
    }

    fn draw_mix(&mut self, span: BlendSpan, part: f32) -> Option<Weak<Image>> {
        let pictures = (self.target.as_ref()?.image(), self.over.as_ref()?.image());
        let blender = Blender::fit(self.blender.take(), &self.key, pictures, self.view, self.mode);
        let image = blender.draw(part);
        self.blender = Some(blender);
        self.mix = Some(Mix {
            span,
            part,
            view: self.view,
            mode: self.mode,
        });
        Some(image)
    }
}
