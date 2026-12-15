//! The buffers and the pictures of a glTF: the binary chunk of a `.glb`, a
//! `data:` uri, or a file next to a `.gltf`.

use std::borrow::Cow;

use anyhow::{Result, anyhow, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use gltf::{Buffer, Document, Glb, buffer, image, json::Root};
use percent_encoding::percent_decode_str;

#[cfg(feature = "model-formats")]
use super::meshopt;
use super::parse::EmbeddedImage;

/// Reads a file the model names, by its path relative to the folder of the
/// model, `None` when there is no such file.
pub(crate) type ModelFiles<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;

/// Every buffer of a glTF in its order, the binary chunk borrowed.
pub(super) type Buffers<'a> = [Cow<'a, [u8]>];

/// The document of a `.glb` or a `.gltf`, checked by gltf, and the binary
/// chunk of a `.glb`. gltf turns away a file that requires an extension it
/// does not know, and the engine decodes `EXT_meshopt_compression` itself.
pub(super) fn open<'a>(data: &'a [u8], name: &str) -> Result<(Document, Option<Cow<'a, [u8]>>)> {
    let (json, blob) = if data.starts_with(b"glTF") {
        let glb = Glb::from_slice(data).map_err(|err| anyhow!("{name}: {err}"))?;
        (glb.json, glb.bin)
    } else {
        (Cow::Borrowed(data), None)
    };
    let root = Root::from_slice(&json).map_err(|err| anyhow!("{name}: {err}"))?;
    #[cfg(feature = "model-formats")]
    let root = meshopt::supported(root);
    let document = Document::from_json(root).map_err(|err| anyhow!("{name}: {err}"))?;
    Ok((document, blob))
}

/// The buffers of `document`, a file only through `files`, which a `.glb`
/// does not have.
pub(super) fn buffers<'a>(
    document: &Document,
    blob: Option<&'a [u8]>,
    name: &str,
    files: Option<ModelFiles>,
) -> Result<Vec<Cow<'a, [u8]>>> {
    let buffers = document
        .buffers()
        .map(|buffer| {
            let what = format!("buffer {}", buffer.index());
            #[cfg(feature = "model-formats")]
            if meshopt::is_fallback(&buffer)? {
                return Ok(Cow::Owned(vec![0; buffer.length()]));
            }
            let bytes = match buffer.source() {
                buffer::Source::Bin => Cow::Borrowed(
                    blob.ok_or_else(|| anyhow!("{name}: {what} is the binary chunk, which the file lacks"))?,
                ),
                buffer::Source::Uri(uri) => Cow::Owned(uri_bytes(uri, &what, name, files)?),
            };
            ensure!(
                bytes.len() >= buffer.length(),
                "{name}: {what} has {} bytes of its {}",
                bytes.len(),
                buffer.length()
            );
            Ok(bytes)
        })
        .collect::<Result<Vec<_>>>()?;
    #[cfg(feature = "model-formats")]
    let buffers = meshopt::decoded(document, buffers, name)?;
    Ok(buffers)
}

/// The bytes of every picture of `document`, in a buffer or in a file.
pub(super) fn images(
    document: &Document,
    buffers: &Buffers,
    name: &str,
    files: Option<ModelFiles>,
) -> Result<Vec<EmbeddedImage>> {
    document
        .images()
        .map(|image| {
            let what = format!("image {}", image.index());
            let bytes = match image.source() {
                image::Source::View { view, .. } => buffer(buffers, view.buffer())
                    .and_then(|bytes| bytes.get(view.offset()..view.offset() + view.length()))
                    .ok_or_else(|| anyhow!("{name}: {what} lies past the end of its buffer"))?
                    .to_vec(),
                image::Source::Uri { uri, .. } => uri_bytes(uri, &what, name, files)?,
            };
            Ok(EmbeddedImage {
                name: format!("{name}#{}", image.index()),
                bytes,
                levels: None,
            })
        })
        .collect()
}

/// The bytes of `buffer`, what an accessor reader asks for.
pub(super) fn buffer<'a>(buffers: &'a Buffers, buffer: Buffer) -> Option<&'a [u8]> {
    buffers.get(buffer.index()).map(AsRef::as_ref)
}

fn uri_bytes(uri: &str, what: &str, name: &str, files: Option<ModelFiles>) -> Result<Vec<u8>> {
    if let Some(data) = uri.strip_prefix("data:") {
        let Some((_, encoded)) = data.split_once(";base64,") else {
            bail!("{name}: {what} is a data uri that is not base64");
        };
        return STANDARD
            .decode(encoded)
            .map_err(|err| anyhow!("{name}: {what} is a data uri of bad base64: {err}"));
    }
    let Some(files) = files else {
        bail!("{name}: {what} is the external file {uri}, only a .glb with its data inside loads");
    };
    let path = percent_decode_str(uri)
        .decode_utf8()
        .map_err(|err| anyhow!("{name}: {what} names {uri}, not UTF-8: {err}"))?;
    files(&path).ok_or_else(|| anyhow!("{name}: {what} is the file {path}, which is not next to it"))
}
