//! Decoder planes to an RGBA image on the GPU. Two textures take the
//! decoder's planes as they are, 8 bit NV12 or 10 bit P010, one fullscreen pass
//! converts them into the image the `ImageView` draws, so aspect modes, corner
//! radii and flips work on a video frame like on any picture.

use std::{
    cell::RefCell,
    sync::{Arc, Weak as SharedWeak},
};

use bytemuck::{Pod, Zeroable};
use wgpu::{
    BindGroup, Extent3d, Origin3d, Queue, TexelCopyBufferLayout, TexelCopyTextureInfo, Texture,
    TextureAspect, TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureViewDescriptor,
};

use crate::{
    deps::refs::{Weak, main_lock::MainLock},
    gm::flat::Size,
    image::Image,
    render::uniform::UniformBind,
    video::{
        decoder::{Matrix, Planes, Transfer},
        gpu_pass::GpuPass,
    },
    window::Window,
};

const SHADER: &str = include_str!("nv12.wgsl");

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Pod, Zeroable)]
struct Nv12Params {
    full_range: u32,
    matrix:     u32,
    ten_bit:    u32,
    transfer:   u32,
}

fn pass() -> &'static GpuPass {
    static PASS: MainLock<GpuPass> = MainLock::new();
    PASS.get_or_init(|| GpuPass::new("video_nv12", SHADER))
}

/// The planes and the image of one video, sized to its frames.
pub(crate) struct Nv12Target {
    size:    Size<u32>,
    ten_bit: bool,
    y:       Texture,
    uv:      Texture,
    bind:    BindGroup,
    params:  UniformBind<Nv12Params>,
    image:   Weak<Image>,
    /// The planes the image shows. Weak, their samples are on the GPU.
    shown:   RefCell<SharedWeak<Planes>>,
}

impl Nv12Target {
    /// `ten_bit` planes hold 2 bytes per sample. They go up as 2 and 4 byte
    /// texels of 8 bit channels and the shader joins the bytes, so no 16 bit
    /// texture format is needed, those are an optional device feature.
    pub(crate) fn new(key: &str, size: Size<u32>, ten_bit: bool) -> Self {
        let (y_format, uv_format) = if ten_bit {
            (TextureFormat::Rg8Unorm, TextureFormat::Rgba8Unorm)
        } else {
            (TextureFormat::R8Unorm, TextureFormat::Rg8Unorm)
        };
        let y = plane_texture("video_y", size, y_format);
        let uv = plane_texture("video_uv", chroma_size(size), uv_format);
        let y_view = y.create_view(&TextureViewDescriptor::default());
        let uv_view = uv.create_view(&TextureViewDescriptor::default());

        let bind = pass().bind(&y_view, &uv_view);
        let params = UniformBind::from(pass().params.clone());
        let image = Image::render_target(&format!("{key}-{}x{}", size.width, size.height), size);

        Self {
            size,
            ten_bit,
            y,
            uv,
            bind,
            params,
            image,
            shown: RefCell::default(),
        }
    }

    pub(crate) fn size(&self) -> Size<u32> {
        self.size
    }

    /// The target takes planes of this size and sample width.
    pub(crate) fn fits(&self, planes: &Planes) -> bool {
        self.size == Size::new(planes.width, planes.height) && self.ten_bit == planes.ten_bit
    }

    pub(crate) fn image(&self) -> Weak<Image> {
        self.image
    }

    /// Uploads the planes and converts them into the image. Planes the image
    /// already shows cost nothing.
    pub(crate) fn show(&self, planes: &Arc<Planes>) {
        let new = Arc::downgrade(planes);
        if self.shown.borrow().ptr_eq(&new) {
            return;
        }
        self.shown.replace(new);
        let queue = Window::queue();
        write_plane(queue, &self.y, &planes.y, planes.y_stride, self.size);
        write_plane(
            queue,
            &self.uv,
            &planes.uv,
            planes.uv_stride,
            chroma_size(self.size),
        );
        self.params.update(Nv12Params {
            full_range: u32::from(planes.full_range),
            matrix:     match planes.matrix {
                Matrix::Bt709 => 0,
                Matrix::Bt601 => 1,
                Matrix::Bt2020 => 2,
            },
            ten_bit:    u32::from(planes.ten_bit),
            transfer:   match planes.transfer {
                Transfer::Sdr => 0,
                Transfer::Pq => 1,
                Transfer::Hlg => 2,
            },
        });

        pass().draw(&self.bind, self.params.bind(), self.image.view());
    }
}

fn chroma_size(size: Size<u32>) -> Size<u32> {
    Size::new(size.width.div_ceil(2), size.height.div_ceil(2))
}

fn plane_texture(label: &str, size: Size<u32>, format: TextureFormat) -> Texture {
    Window::device().create_texture(&TextureDescriptor {
        label: Some(label),
        size: Extent3d {
            width:                 size.width,
            height:                size.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

/// The rows as the decoder laid them out, `stride` bytes each, so no repack.
fn write_plane(queue: &Queue, texture: &Texture, data: &[u8], stride: u32, size: Size<u32>) {
    queue.write_texture(
        TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: Origin3d::ZERO,
            aspect: TextureAspect::All,
        },
        data,
        TexelCopyBufferLayout {
            offset:         0,
            bytes_per_row:  Some(stride),
            rows_per_image: Some(size.height),
        },
        Extent3d {
            width:                 size.width,
            height:                size.height,
            depth_or_array_layers: 1,
        },
    );
}
