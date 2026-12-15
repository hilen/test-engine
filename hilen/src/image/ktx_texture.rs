//! KTX2 pictures, the way a game ships its textures: GPU blocks, BC or
//! ASTC, often in Zstandard, every mip level made ahead. They decode to
//! RGBA pixels here, so every GPU and a browser draw them the same way.

#[cfg(feature = "model-formats")]
use anyhow::{Result, anyhow, bail, ensure};
#[cfg(feature = "model-formats")]
use ktx2::{Format, Reader, SupercompressionScheme};
#[cfg(feature = "model-formats")]
use ruzstd::decoding::FrameDecoder;
#[cfg(feature = "model-formats")]
use texture2ddecoder::{
    decode_astc, decode_bc1, decode_bc1a, decode_bc2, decode_bc3, decode_bc4, decode_bc5, decode_bc7,
};

#[cfg(feature = "model-formats")]
use crate::{gm::flat::Size, image::TextureLevels};

/// The first 12 bytes of every KTX2 file.
const IDENTIFIER: [u8; 12] = [
    0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A,
];

/// Decodes the blocks of 1 level into pixels, 4 bytes each, blue first.
#[cfg(feature = "model-formats")]
type Decode = Box<dyn Fn(&[u8], usize, usize, &mut [u32]) -> Result<(), &'static str>>;

pub(crate) fn is_ktx2(bytes: &[u8]) -> bool {
    bytes.starts_with(&IDENTIFIER)
}

/// Every level of a 2D KTX2 picture as RGBA pixels. A 2 channel format like
/// BC5 decodes with a blue of 0, which `mesh.wgsl` takes for a normal map
/// with no z. Any thread.
#[cfg(feature = "model-formats")]
pub(crate) fn levels(bytes: &[u8]) -> Result<TextureLevels> {
    let reader = Reader::new(bytes).map_err(|err| anyhow!("not a KTX2 file: {err:?}"))?;
    let header = reader.header();
    ensure!(
        header.pixel_depth <= 1 && header.layer_count <= 1 && header.face_count == 1,
        "only a 2D KTX2 picture draws, not a volume, an array or a cube"
    );
    let format = header.format.ok_or_else(|| anyhow!("a KTX2 picture of no Vulkan format"))?;
    let decode = decoder(format)?;
    let mut levels = Vec::with_capacity(reader.levels().len());
    for (index, level) in reader.levels().enumerate() {
        let at_level = |full: u32| (full >> index).max(1);
        let size = Size::new(at_level(header.pixel_width), at_level(header.pixel_height));
        let blocks = match header.supercompression_scheme {
            None => level.data.to_vec(),
            Some(SupercompressionScheme::Zstandard) => {
                let mut blocks = Vec::with_capacity(usize::try_from(level.uncompressed_byte_length)?);
                FrameDecoder::new()
                    .decode_all_to_vec(level.data, &mut blocks)
                    .map_err(|err| anyhow!("level {index} of a KTX2 picture: {err}"))?;
                blocks
            }
            Some(other) => bail!("a KTX2 picture in {other:?}, only Zstandard decodes"),
        };
        let (width, height) = (usize::try_from(size.width)?, usize::try_from(size.height)?);
        let mut pixels = vec![0u32; width * height];
        decode(&blocks, width, height, &mut pixels)
            .map_err(|err| anyhow!("level {index} of a {format:?} KTX2 picture: {err}"))?;
        levels.push((rgba(&pixels), size));
    }
    ensure!(!levels.is_empty(), "a KTX2 picture with no level");
    Ok(TextureLevels {
        levels,
        size: Size::new(header.pixel_width, header.pixel_height),
        channels: 4,
    })
}

/// The decoder of a block format, sRGB or not, the bytes stay as they are.
#[cfg(feature = "model-formats")]
fn decoder(format: Format) -> Result<Decode> {
    let astc = |width: usize, height: usize| -> Decode {
        Box::new(move |blocks, w, h, pixels| decode_astc(blocks, w, h, width, height, pixels))
    };
    Ok(match format {
        Format::BC1_RGB_UNORM_BLOCK | Format::BC1_RGB_SRGB_BLOCK => Box::new(decode_bc1),
        Format::BC1_RGBA_UNORM_BLOCK | Format::BC1_RGBA_SRGB_BLOCK => Box::new(decode_bc1a),
        Format::BC2_UNORM_BLOCK | Format::BC2_SRGB_BLOCK => Box::new(decode_bc2),
        Format::BC3_UNORM_BLOCK | Format::BC3_SRGB_BLOCK => Box::new(decode_bc3),
        Format::BC4_UNORM_BLOCK => Box::new(decode_bc4),
        Format::BC5_UNORM_BLOCK => Box::new(decode_bc5),
        Format::BC7_UNORM_BLOCK | Format::BC7_SRGB_BLOCK => Box::new(decode_bc7),
        Format::ASTC_4x4_UNORM_BLOCK | Format::ASTC_4x4_SRGB_BLOCK => astc(4, 4),
        Format::ASTC_5x5_UNORM_BLOCK | Format::ASTC_5x5_SRGB_BLOCK => astc(5, 5),
        Format::ASTC_6x6_UNORM_BLOCK | Format::ASTC_6x6_SRGB_BLOCK => astc(6, 6),
        Format::ASTC_8x8_UNORM_BLOCK | Format::ASTC_8x8_SRGB_BLOCK => astc(8, 8),
        Format::R8G8B8A8_UNORM | Format::R8G8B8A8_SRGB => Box::new(|blocks, w, h, pixels| {
            let texels = blocks.get(..w * h * 4).ok_or("Not enough data to decode image!")?;
            for (pixel, [r, g, b, a]) in pixels.iter_mut().zip(texels.as_chunks::<4>().0) {
                *pixel = u32::from_le_bytes([*b, *g, *r, *a]);
            }
            Ok(())
        }),
        other => bail!("a KTX2 picture in {other:?}, which does not decode"),
    })
}

/// The decoders give blue, green, red and alpha in each little endian
/// number, the GPU takes red first.
#[cfg(feature = "model-formats")]
fn rgba(pixels: &[u32]) -> Vec<u8> {
    pixels
        .iter()
        .flat_map(|pixel| {
            let [b, g, r, a] = pixel.to_le_bytes();
            [r, g, b, a]
        })
        .collect()
}

#[cfg(all(test, feature = "model-formats"))]
mod test {
    use ktx2::Format;
    use ruzstd::encoding::{CompressionLevel, compress_to_vec};

    use super::{is_ktx2, levels};

    /// A KTX2 file in Zstandard with 1 data format descriptor of 1 sample,
    /// enough for the reader, and `levels` of blocks, the biggest first.
    fn ktx2(format: Format, side: u32, levels: &[Vec<u8>]) -> Vec<u8> {
        let level_count = u32::try_from(levels.len()).unwrap();
        let mut file = super::IDENTIFIER.to_vec();
        for number in [format.value(), 1, side, side, 0, 0, 1, level_count, 2] {
            file.extend(number.to_le_bytes());
        }
        let dfd_offset = 80 + 24 * level_count;
        let dfd = descriptor();
        for number in [dfd_offset, u32::try_from(dfd.len()).unwrap(), 0, 0] {
            file.extend(number.to_le_bytes());
        }
        file.extend([0u8; 16]);
        let compressed: Vec<Vec<u8>> = levels
            .iter()
            .map(|blocks| compress_to_vec(blocks.as_slice(), CompressionLevel::Fastest))
            .collect();
        let mut offset = u64::from(dfd_offset) + dfd.len() as u64;
        for (blocks, packed) in levels.iter().zip(&compressed) {
            for number in [offset, packed.len() as u64, blocks.len() as u64] {
                file.extend(number.to_le_bytes());
            }
            offset += packed.len() as u64;
        }
        file.extend(dfd);
        for packed in compressed {
            file.extend(packed);
        }
        file
    }

    fn descriptor() -> Vec<u8> {
        let mut block = vec![0u8; 4];
        block.extend(2u16.to_le_bytes());
        block.extend(40u16.to_le_bytes());
        block.extend([128, 1, 2, 0, 3, 3, 0, 0, 16, 0, 0, 0, 0, 0, 0, 0]);
        block.extend([0, 0, 127, 0, 0, 0, 0, 0]);
        block.extend(0u32.to_le_bytes());
        block.extend(u32::MAX.to_le_bytes());
        let mut dfd = u32::try_from(block.len() + 4).unwrap().to_le_bytes().to_vec();
        dfd.extend(block);
        dfd
    }

    /// Fields of `(value, bits)` packed from the lowest bit up.
    fn packed(fields: &[(u32, u32)]) -> Vec<u8> {
        let mut bits: u128 = 0;
        let mut at = 0;
        for (value, width) in fields {
            bits |= u128::from(*value) << at;
            at += width;
        }
        assert_eq!(at, 128, "a block is 128 bits");
        bits.to_le_bytes().to_vec()
    }

    /// A BC7 block in mode 6 of 1 color, each channel odd, which mode 6
    /// keeps as its 7 high bits and a p bit of 1.
    fn bc7_solid([r, g, b, a]: [u8; 4]) -> Vec<u8> {
        let half = |channel: u8| u32::from(channel >> 1);
        let mut fields = vec![(1 << 6, 7)];
        for channel in [r, g, b, a] {
            fields.extend([(half(channel), 7), (half(channel), 7)]);
        }
        fields.extend([(1, 1), (1, 1), (0, 3)]);
        fields.extend([(0, 4); 15]);
        packed(&fields)
    }

    fn pixels(level: &(Vec<u8>, crate::gm::flat::Size<u32>)) -> Vec<[u8; 4]> {
        level.0.as_chunks::<4>().0.to_vec()
    }

    #[test]
    fn bc7_decodes_every_level_of_the_file() {
        let big = [201, 101, 51, 255];
        let small = [11, 233, 77, 255];
        let file = ktx2(
            Format::BC7_SRGB_BLOCK,
            8,
            &[bc7_solid(big).repeat(4), bc7_solid(small)],
        );
        assert!(is_ktx2(&file));

        let decoded = levels(&file).unwrap();

        assert_eq!(decoded.channels, 4);
        assert_eq!((decoded.size.width, decoded.size.height), (8, 8));
        assert_eq!(decoded.levels.len(), 2);
        assert_eq!((decoded.levels[1].1.width, decoded.levels[1].1.height), (4, 4));
        assert!(pixels(&decoded.levels[0]).iter().all(|pixel| *pixel == big));
        assert!(pixels(&decoded.levels[1]).iter().all(|pixel| *pixel == small));
    }

    // The mesh shader takes a blue under 0.5 for a normal map with no z.
    #[test]
    fn bc5_decodes_with_a_blue_of_0() {
        let block = [200, 200, 0, 0, 0, 0, 0, 0, 100, 100, 0, 0, 0, 0, 0, 0].to_vec();
        let decoded = levels(&ktx2(Format::BC5_UNORM_BLOCK, 4, &[block])).unwrap();
        assert!(pixels(&decoded.levels[0]).iter().all(|pixel| *pixel == [200, 100, 0, 255]));
    }

    // A void extent block is 1 color of 4 16 bit channels.
    #[test]
    fn astc_decodes_a_block_of_1_color() {
        let mut block = vec![0xFC, 0xFD, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF];
        for channel in [30u16, 60, 90, 255] {
            block.extend((channel * 257).to_le_bytes());
        }
        let decoded = levels(&ktx2(Format::ASTC_4x4_SRGB_BLOCK, 4, &[block])).unwrap();
        assert!(pixels(&decoded.levels[0]).iter().all(|pixel| *pixel == [30, 60, 90, 255]));
    }

    #[test]
    fn a_cut_file_is_an_error() {
        let file = ktx2(Format::BC7_UNORM_BLOCK, 4, &[bc7_solid([1, 1, 1, 1])]);
        assert!(levels(&file[..file.len() - 8]).is_err());
        assert!(!is_ktx2(b"\x89PNG\r\n\x1a\n"));
    }
}
