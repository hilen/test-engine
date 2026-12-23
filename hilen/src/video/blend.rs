//! The mix of the 2 pictures around a cut in the preview. Both are images
//! already, each converted from its own planes, and 1 pass mixes them on a
//! canvas the view then shows like any picture.

use bytemuck::{Pod, Zeroable};
use wgpu::BindGroup;

use crate::{
    deps::refs::{Weak, main_lock::MainLock, manage::DataManager},
    gm::{LossyConvert, flat::Size},
    image::Image,
    render::uniform::UniformBind,
    ui::ImageMode,
    video::gpu_pass::GpuPass,
};

const SHADER: &str = include_str!("blend.wgsl");

/// The longest side of a canvas, a size every GPU has textures for.
const MAX_SIDE: f64 = 4096.0;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Pod, Zeroable)]
struct BlendParams {
    out_scale:  [f32; 2],
    over_scale: [f32; 2],
    part:       f32,
    padding:    f32,
}

fn pass() -> &'static GpuPass {
    static PASS: MainLock<GpuPass> = MainLock::new();
    PASS.get_or_init(|| GpuPass::new("video_blend", SHADER))
}

/// Where the 2 pictures of a blend lie on what the view shows.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Canvas {
    size:       Size<u32>,
    out_scale:  [f32; 2],
    over_scale: [f32; 2],
}

impl Canvas {
    /// 2 pictures of 1 shape fill the canvas. Of 2 shapes each lies on a
    /// canvas of the shape of the view the way it does when it shows alone,
    /// so neither jumps where the blend begins or ends.
    fn new(out: Size<u32>, over: Size<u32>, view: Size, mode: ImageMode) -> Self {
        let bigger = if u64::from(over.width) * u64::from(over.height)
            > u64::from(out.width) * u64::from(out.height)
        {
            over
        } else {
            out
        };
        let whole = Self {
            size:       bigger,
            out_scale:  [1.0; 2],
            over_scale: [1.0; 2],
        };
        let one_shape =
            u64::from(out.width) * u64::from(over.height) == u64::from(over.width) * u64::from(out.height);
        if one_shape || mode == ImageMode::Fill || view.width <= 0.0 || view.height <= 0.0 {
            return whole;
        }

        let shape = f64::from(view.width) / f64::from(view.height);
        let sides = |size: Size<u32>| (f64::from(size.width.max(1)), f64::from(size.height.max(1)));
        // High enough that neither picture is scaled down.
        let high = [out, over].map(sides).into_iter().fold(0.0_f64, |high, (width, height)| {
            high.max(height).max(width / shape)
        });
        let high = high.min(MAX_SIDE).min(MAX_SIDE / shape);
        let wide = high * shape;
        let scale = |size: Size<u32>| -> [f32; 2] {
            let (width, height) = sides(size);
            let (across, down) = (wide / width, high / height);
            let scale = if mode == ImageMode::AspectFill {
                across.max(down)
            } else {
                across.min(down)
            };
            [(across / scale).lossy_convert(), (down / scale).lossy_convert()]
        };
        Self {
            size:       Size::new(
                wide.round().max(1.0).lossy_convert(),
                high.round().max(1.0).lossy_convert(),
            ),
            out_scale:  scale(out),
            over_scale: scale(over),
        }
    }
}

/// The canvas of the blends of 1 video.
pub(super) struct Blender {
    canvas:   Canvas,
    pictures: (Weak<Image>, Weak<Image>),
    textures: BindGroup,
    params:   UniformBind<BlendParams>,
    image:    Weak<Image>,
}

impl Blender {
    /// The blender for these 2 images in a view of this size, `old` when it
    /// still fits.
    pub(super) fn fit(
        old: Option<Self>,
        key: &str,
        pictures: (Weak<Image>, Weak<Image>),
        view: Size,
        mode: ImageMode,
    ) -> Self {
        let canvas = Canvas::new(pictures.0.size, pictures.1.size, view, mode);
        let mut image = None;
        if let Some(old) = old {
            if old.canvas == canvas && old.pictures == pictures {
                return old;
            }
            if old.canvas.size == canvas.size {
                image = Some(old.image);
            } else {
                // A view that is resized would leave a canvas for each size.
                old.image.free();
            }
        }
        let size = canvas.size;
        Self {
            canvas,
            textures: pass().bind(pictures.0.view(), pictures.1.view()),
            pictures,
            params: UniformBind::from(pass().params.clone()),
            image: image.unwrap_or_else(|| {
                Image::render_target(&format!("{key}-blend-{}x{}", size.width, size.height), size)
            }),
        }
    }

    pub(super) fn size(&self) -> Size<u32> {
        self.canvas.size
    }

    /// `part` is how much of the mix is the picture that comes in.
    pub(super) fn draw(&self, part: f32) -> Weak<Image> {
        self.params.update(BlendParams {
            out_scale: self.canvas.out_scale,
            over_scale: self.canvas.over_scale,
            part,
            padding: 0.0,
        });
        pass().draw(&self.textures, self.params.bind(), self.image.view());
        self.image
    }
}

#[cfg(test)]
mod test {
    use crate::{gm::flat::Size, ui::ImageMode, video::blend::Canvas};

    fn near(have: [f32; 2], want: [f32; 2]) -> bool {
        have.iter().zip(want).all(|(have, want)| (have - want).abs() < 1e-3)
    }

    /// 2 pictures of 1 shape need no view, the bigger one gives the pixels.
    #[test]
    fn pictures_of_one_shape_fill_the_canvas() {
        let canvas = Canvas::new(
            Size::new(1280, 720),
            Size::new(1920, 1080),
            Size::new(500.0, 500.0),
            ImageMode::AspectFit,
        );
        assert_eq!(canvas.size, Size::new(1920, 1080));
        assert!(near(canvas.out_scale, [1.0, 1.0]) && near(canvas.over_scale, [1.0, 1.0]));
    }

    /// A wide and a square picture in a view of another shape. Each lies on
    /// the canvas where the view shows it alone.
    #[test]
    fn pictures_of_two_shapes_lie_where_the_view_shows_them() {
        let (wide, square) = (Size::new(1600, 800), Size::new(800, 800));
        let view = Size::new(300.0, 200.0);
        let canvas = Canvas::new(wide, square, view, ImageMode::AspectFit);
        assert_eq!(canvas.size, Size::new(1600, 1067));
        // The wide one has bars above and below, a quarter of the canvas.
        assert!(near(canvas.out_scale, [1.0, 4.0 / 3.0]), "{canvas:?}");
        // The square one has bars at the sides, a third of the canvas.
        assert!(near(canvas.over_scale, [1.5, 1.0]), "{canvas:?}");

        let canvas = Canvas::new(wide, square, view, ImageMode::AspectFill);
        assert!(near(canvas.out_scale, [0.75, 1.0]), "{canvas:?}");
        assert!(near(canvas.over_scale, [1.0, 2.0 / 3.0]), "{canvas:?}");

        let canvas = Canvas::new(wide, square, view, ImageMode::Fill);
        assert!(near(canvas.out_scale, [1.0, 1.0]) && near(canvas.over_scale, [1.0, 1.0]));
    }

    #[test]
    fn a_canvas_never_gets_bigger_than_a_texture() {
        let canvas = Canvas::new(
            Size::new(2160, 3840),
            Size::new(3840, 2160),
            Size::new(3000.0, 1000.0),
            ImageMode::AspectFit,
        );
        assert_eq!(canvas.size, Size::new(4096, 1365));
    }
}
