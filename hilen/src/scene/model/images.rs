//! Decodes the embedded images of a model off the main thread.

use anyhow::Result;
#[cfg(any(wasm, not(feature = "model-formats")))]
use anyhow::bail;

use super::parse::{EmbeddedImage, ModelSource};
#[cfg(not_wasm)]
use crate::image::TextureRawData;
use crate::image::{TextureLevels, ktx_texture};

/// Decodes every embedded image that has no levels yet and builds its mip
/// levels, spread over the cores, so the upload on the main thread only
/// makes the textures. A map with 1510 png images froze its window while
/// the main thread decoded them. An image that does not decode keeps no
/// levels, the upload then loads it the old way and reports it. Any thread.
pub(crate) fn decode(source: &mut ModelSource) {
    let images: Vec<&mut EmbeddedImage> = source
        .images
        .iter_mut()
        .filter(|image| image.levels.is_none() && decodes_here(&image.bytes))
        .collect();
    if images.is_empty() {
        return;
    }
    #[cfg(not_wasm)]
    {
        use std::{num::NonZeroUsize, thread};

        let mut images = images;
        let workers = thread::available_parallelism().map_or(1, NonZeroUsize::get).min(images.len());
        let chunk = images.len().div_ceil(workers);
        thread::scope(|scope| {
            for slice in images.chunks_mut(chunk) {
                scope.spawn(move || {
                    for image in slice {
                        decode_one(image);
                    }
                });
            }
        });
    }
    #[cfg(wasm)]
    for image in images {
        decode_one(image);
    }
}

/// A browser decodes a jpeg itself, so wasm leaves every image to the
/// upload but a KTX2 one, which a browser does not read.
fn decodes_here(bytes: &[u8]) -> bool {
    cfg!(not_wasm) || ktx_texture::is_ktx2(bytes)
}

fn decode_one(image: &mut EmbeddedImage) {
    let decoded = if ktx_texture::is_ktx2(&image.bytes) {
        ktx_levels(&image.bytes)
    } else {
        file_levels(&image.bytes)
    };
    match decoded {
        Ok(levels) => image.levels = Some(levels),
        Err(err) => log::warn!("{} did not decode, the upload tries again: {err}", image.name),
    }
}

/// The levels a KTX2 file holds, every one of them made ahead.
#[cfg(feature = "model-formats")]
fn ktx_levels(bytes: &[u8]) -> Result<TextureLevels> {
    ktx_texture::levels(bytes)
}

#[cfg(not(feature = "model-formats"))]
fn ktx_levels(bytes: &[u8]) -> Result<TextureLevels> {
    bail!(
        "a KTX2 picture of {} bytes needs the model-formats feature",
        bytes.len()
    )
}

/// The levels of a png or a jpeg, built from its pixels.
#[cfg(not_wasm)]
fn file_levels(bytes: &[u8]) -> Result<TextureLevels> {
    TextureRawData::from_file_bytes(bytes).map(TextureRawData::into_levels)
}

#[cfg(wasm)]
fn file_levels(bytes: &[u8]) -> Result<TextureLevels> {
    bail!(
        "a browser decodes the {} bytes of a png or a jpeg itself",
        bytes.len()
    )
}

#[cfg(all(test, not_wasm))]
mod test {
    use std::{fs, path::PathBuf};

    use super::*;
    use crate::scene::model::parse::parse_glb;

    #[test]
    fn every_embedded_image_is_decoded_with_its_mips() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/models/textured_cube.glb");
        let mut source = parse_glb(&fs::read(&path).unwrap(), "textured_cube.glb").unwrap();
        assert!(source.images.iter().all(|image| image.levels.is_none()));

        decode(&mut source);

        let levels = source.images[0].levels.as_ref().expect("the jpeg decodes");
        assert_eq!(levels.channels, 4);
        assert!(levels.size.width > 0);
        #[cfg(feature = "gpu")]
        assert!(levels.levels.len() > 1, "the mips are built");
    }

    #[test]
    fn an_image_that_does_not_decode_is_left_to_the_upload() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/models/textured_cube.glb");
        let mut source = parse_glb(&fs::read(&path).unwrap(), "textured_cube.glb").unwrap();
        source.images[0].bytes = b"not a picture".to_vec();

        decode(&mut source);

        assert!(source.images[0].levels.is_none());
    }
}
