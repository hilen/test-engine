//! The buffer views of `EXT_meshopt_compression`, decoded from their
//! compressed bytes into the buffer the view itself names, a fallback
//! buffer that holds no data in the file.

use std::{array::from_fn, borrow::Cow};

use anyhow::{Result, anyhow, bail, ensure};
use gltf::{Buffer, Document, json::Root};
use meshopt_rs::{
    index::{buffer::decode_index_buffer, sequence::decode_index_sequence},
    vertex::{
        buffer::decode_vertex_buffer,
        filter::{decode_filter_exp, decode_filter_oct_8, decode_filter_oct_16, decode_filter_quat},
    },
};
use serde::Deserialize;

pub(super) const MESHOPT: &str = "EXT_meshopt_compression";

/// The extension on a buffer view.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Compressed {
    buffer:      usize,
    #[serde(default)]
    byte_offset: usize,
    byte_length: usize,
    byte_stride: usize,
    count:       usize,
    mode:        Mode,
    #[serde(default)]
    filter:      Filter,
}

#[derive(Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum Mode {
    Attributes,
    Triangles,
    Indices,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum Filter {
    #[default]
    None,
    Octahedral,
    Quaternion,
    Exponential,
}

/// The extension on a buffer, whose data the compressed views give.
#[derive(Deserialize)]
struct Fallback {
    #[serde(default)]
    fallback: bool,
}

/// Whether `buffer` is filled by the compressed views, not by the file.
pub(super) fn is_fallback(buffer: &Buffer) -> Result<bool> {
    buffer.extension_value(MESHOPT).map_or(Ok(false), |value| {
        Ok(serde_json::from_value::<Fallback>(value.clone())?.fallback)
    })
}

/// `root` with the extension off its required list, the engine decodes it.
pub(super) fn supported(mut root: Root) -> Root {
    root.extensions_required.retain(|extension| extension != MESHOPT);
    root
}

/// `buffers` with every compressed view of `document` decoded into its place.
pub(super) fn decoded<'a>(
    document: &Document,
    mut buffers: Vec<Cow<'a, [u8]>>,
    name: &str,
) -> Result<Vec<Cow<'a, [u8]>>> {
    for view in document.views() {
        let Some(value) = view.extension_value(MESHOPT) else {
            continue;
        };
        let what = format!("{name}: view {}", view.index());
        let compressed: Compressed = serde_json::from_value(value.clone())?;
        let source = buffers
            .get(compressed.buffer)
            .and_then(|buffer| {
                buffer.get(compressed.byte_offset..compressed.byte_offset + compressed.byte_length)
            })
            .ok_or_else(|| anyhow!("{what} names bytes past the end of buffer {}", compressed.buffer))?
            .to_vec();
        let size = compressed.count * compressed.byte_stride;
        ensure!(
            size <= view.length(),
            "{what} decodes to {size} bytes, more than its {}",
            view.length()
        );
        let target = buffers
            .get_mut(view.buffer().index())
            .and_then(|buffer| buffer.to_mut().get_mut(view.offset()..view.offset() + size))
            .ok_or_else(|| anyhow!("{what} lies past the end of buffer {}", view.buffer().index()))?;
        match compressed.mode {
            Mode::Attributes => vertices(target, compressed.byte_stride, &source),
            Mode::Triangles => indices(target, compressed.byte_stride, &source, true),
            Mode::Indices => indices(target, compressed.byte_stride, &source, false),
        }
        .map_err(|err| anyhow!("{what}: {err}"))?;
        filter(target, compressed.byte_stride, &compressed.filter).map_err(|err| anyhow!("{what}: {err}"))?;
    }
    Ok(buffers)
}

/// The vertex codec takes the size of a vertex from its type, so each
/// stride the extension allows, a multiple of 4 up to 256, is its own call.
fn vertices(target: &mut [u8], stride: usize, source: &[u8]) -> Result<()> {
    macro_rules! by_stride {
        ($($stride:literal)*) => {
            match stride {
                $($stride => decode_vertex_buffer(target.as_chunks_mut::<$stride>().0, source),)*
                _ => bail!("a vertex stride of {stride}, not a multiple of 4 up to 256"),
            }
        };
    }
    by_stride!(
        4 8 12 16 20 24 28 32 36 40 44 48 52 56 60 64 68 72 76 80 84 88 92 96 100 104 108 112 116 120
        124 128 132 136 140 144 148 152 156 160 164 168 172 176 180 184 188 192 196 200 204 208 212
        216 220 224 228 232 236 240 244 248 252 256
    )
    .map_err(|err| anyhow!("{err:?}"))
}

/// Triangles in the index buffer codec, or a list of indices in the index
/// sequence codec, of 2 or 4 bytes each.
fn indices(target: &mut [u8], stride: usize, source: &[u8], triangles: bool) -> Result<()> {
    // The decoders of meshopt-rs assert these, a bad file would panic there.
    ensure!(
        stride == 2 || stride == 4,
        "an index stride of {stride}, not 2 or 4"
    );
    let count = target.len() / stride;
    ensure!(
        !triangles || count.is_multiple_of(3),
        "{count} indices, not whole triangles"
    );
    let mut decoded = vec![0u32; count];
    if triangles {
        decode_index_buffer(&mut decoded, source)
    } else {
        decode_index_sequence(&mut decoded, source)
    }
    .map_err(|err| anyhow!("{err:?}"))?;
    match stride {
        2 => {
            for (bytes, index) in target.as_chunks_mut::<2>().0.iter_mut().zip(decoded) {
                *bytes = u16::try_from(index)?.to_le_bytes();
            }
        }
        4 => {
            for (bytes, index) in target.as_chunks_mut::<4>().0.iter_mut().zip(decoded) {
                *bytes = index.to_le_bytes();
            }
        }
        _ => unreachable!("the stride is checked above"),
    }
    Ok(())
}

/// The filter that turns the decoded numbers back into their values.
fn filter(target: &mut [u8], stride: usize, filter: &Filter) -> Result<()> {
    match (filter, stride) {
        (Filter::None, _) => {}
        (Filter::Octahedral, 4) => decode_filter_oct_8(target.as_chunks_mut::<4>().0),
        (Filter::Octahedral, 8) => in_u16(target, decode_filter_oct_16),
        (Filter::Quaternion, 8) => in_u16(target, decode_filter_quat),
        (Filter::Exponential, _) if stride.is_multiple_of(4) => {
            let mut numbers: Vec<u32> = target
                .as_chunks::<4>()
                .0
                .iter()
                .map(|bytes| u32::from_le_bytes(*bytes))
                .collect();
            decode_filter_exp(&mut numbers);
            for (bytes, number) in target.as_chunks_mut::<4>().0.iter_mut().zip(numbers) {
                *bytes = number.to_le_bytes();
            }
        }
        _ => bail!("a filter with a stride of {stride}, which the extension does not allow"),
    }
    Ok(())
}

/// Runs a filter of 4 16 bit numbers a vertex on little endian bytes.
fn in_u16(target: &mut [u8], filter: fn(&mut [[u16; 4]])) {
    let mut numbers: Vec<[u16; 4]> = target
        .as_chunks::<8>()
        .0
        .iter()
        .map(|bytes| from_fn(|at| u16::from_le_bytes([bytes[at * 2], bytes[at * 2 + 1]])))
        .collect();
    filter(&mut numbers);
    for (bytes, vertex) in target.as_chunks_mut::<8>().0.iter_mut().zip(numbers) {
        for (at, number) in vertex.into_iter().enumerate() {
            bytes[at * 2..at * 2 + 2].copy_from_slice(&number.to_le_bytes());
        }
    }
}

#[cfg(test)]
mod test {
    use std::array::from_fn;

    use meshopt_rs::{
        index::{
            IndexEncodingVersion,
            buffer::{encode_index_buffer, encode_index_buffer_bound},
        },
        vertex::{
            VertexEncodingVersion,
            buffer::{encode_vertex_buffer, encode_vertex_buffer_bound},
        },
    };

    use super::{indices, vertices};

    /// `count` vertices of `N` bytes, each byte a number of its own.
    fn sample<const N: usize>(count: usize) -> Vec<[u8; N]> {
        (0..count)
            .map(|vertex| from_fn(|at| u8::try_from((vertex * 7 + at * 13) % 256).unwrap()))
            .collect()
    }

    fn encoded<const N: usize>(vertices: &[[u8; N]]) -> Vec<u8> {
        let mut buffer = vec![0; encode_vertex_buffer_bound(vertices.len(), N)];
        let size = encode_vertex_buffer(&mut buffer, vertices, VertexEncodingVersion::V0).unwrap();
        buffer.truncate(size);
        buffer
    }

    #[test]
    fn vertices_of_any_allowed_stride_come_back() {
        let small = sample::<12>(40);
        let mut target = vec![0; 12 * 40];
        vertices(&mut target, 12, &encoded(&small)).unwrap();
        assert_eq!(target, small.concat());

        let wide = sample::<20>(17);
        let mut target = vec![0; 20 * 17];
        vertices(&mut target, 20, &encoded(&wide)).unwrap();
        assert_eq!(target, wide.concat());
    }

    #[test]
    fn triangles_come_back_as_2_or_4_byte_indices() {
        let triangles: Vec<u32> = vec![0, 1, 2, 2, 1, 3, 3, 4, 2, 5, 3, 1];
        let mut buffer = vec![0; encode_index_buffer_bound(triangles.len(), 6)];
        let size = encode_index_buffer(&mut buffer, &triangles, IndexEncodingVersion::V1).unwrap();
        buffer.truncate(size);
        assert_eq!(buffer[0], 0xe1, "the codec of the inferno models");

        let mut short = vec![0; triangles.len() * 2];
        indices(&mut short, 2, &buffer, true).unwrap();
        let read: Vec<u32> = short
            .as_chunks::<2>()
            .0
            .iter()
            .map(|bytes| u32::from(u16::from_le_bytes(*bytes)))
            .collect();
        assert_eq!(rotated(&read), rotated(&triangles));

        let mut long = vec![0; triangles.len() * 4];
        indices(&mut long, 4, &buffer, true).unwrap();
        let read: Vec<u32> = long.as_chunks::<4>().0.iter().map(|bytes| u32::from_le_bytes(*bytes)).collect();
        assert_eq!(rotated(&read), rotated(&triangles));
    }

    /// Each triangle with its smallest corner first. The codec may rotate
    /// the corners of a triangle, the winding stays.
    fn rotated(indices: &[u32]) -> Vec<[u32; 3]> {
        indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|&[a, b, c]| {
                let mut corners = [a, b, c];
                let smallest = corners
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, index)| **index)
                    .map_or(0, |(at, _)| at);
                corners.rotate_left(smallest);
                corners
            })
            .collect()
    }

    #[test]
    fn a_stride_the_extension_does_not_allow_is_an_error() {
        let mut target = vec![0; 6];
        assert!(vertices(&mut target, 6, &[0xa0]).is_err());
        assert!(indices(&mut target, 3, &[0xe1], true).is_err());
        assert!(
            indices(&mut target, 2, &[0xe1], true).is_err(),
            "1 byte holds no triangle"
        );
    }
}
