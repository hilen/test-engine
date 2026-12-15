//! PLY through ply-rs-bw: positions, normals, vertex colors, the uv and the
//! texture a `TextureFile` comment names, the way `MeshLab` writes it.

use std::io::Cursor;

use anyhow::{Result, anyhow};
use log::warn;
use ply_rs_bw::{
    parser::Parser,
    ply::{DefaultElement, Property},
};

use super::{Z_UP, face_normal, file, source};
use crate::{
    gm::{
        LossyConvert,
        color::{U8Color, WHITE},
        flat::Point,
        volume::{Vec3, Vertex3D},
    },
    scene::model::{
        MeshData,
        code_mesh::{Colors, mesh_source},
        gltf_files::ModelFiles,
        material_source::MaterialSource,
        parse::{EmbeddedImage, ModelSource},
    },
};

/// The model of a PLY, z up like Blender writes it.
pub(super) fn read(data: &[u8], name: &str, files: ModelFiles) -> Result<ModelSource> {
    let ply = Parser::<DefaultElement>::new()
        .read_ply(&mut Cursor::new(data))
        .map_err(|err| anyhow!("{name}: {err}"))?;
    let points = ply.payload.get("vertex").map_or(&[][..], Vec::as_slice);
    let faces = ply.payload.get("face").ok_or_else(|| anyhow!("{name}: the PLY has no faces"))?;

    let texture = ply
        .header
        .comments
        .iter()
        .find_map(|comment| comment.trim().strip_prefix("TextureFile "))
        .and_then(|path| {
            let bytes = file(files, path.trim());
            if bytes.is_none() {
                warn!("{name}: texture {path} is not next to it, the model draws without it");
            }
            bytes
        });
    let colored = points.first().is_some_and(|point| channel(point, "red").is_some());

    let mut vertices = Vec::with_capacity(faces.len() * 3);
    for face in faces {
        let corners = list(face, "vertex_indices")
            .or_else(|| list(face, "vertex_index"))
            .ok_or_else(|| anyhow!("{name}: a face of the PLY has no vertex indices"))?;
        let corner = |index: usize| {
            points
                .get(index)
                .ok_or_else(|| anyhow!("{name}: a face names vertex {index} of {}", points.len()))
        };
        // A face of more corners is cut into a fan.
        for pair in corners.get(1..).unwrap_or_default().windows(2) {
            let triangle = [corner(corners[0])?, corner(pair[0])?, corner(pair[1])?];
            let normal = face_normal(triangle.map(position));
            vertices.extend(triangle.map(|point| {
                let mut vertex =
                    Vertex3D::new(position(point), point_normal(point).unwrap_or(normal), uv(point));
                if colored {
                    vertex.color = color(point);
                }
                vertex
            }));
        }
    }

    let mut model = mesh_source(
        MeshData {
            indices: (0..u32::try_from(vertices.len())?).collect(),
            vertices,
        },
        // Vertex colors fade between the corners, a texture keeps the uv.
        if colored && texture.is_none() {
            Colors::Smooth
        } else {
            Colors::Flat
        },
    );
    let images: Vec<EmbeddedImage> = texture
        .map(|bytes| EmbeddedImage {
            name: format!("{name}#texture"),
            bytes,
            levels: None,
        })
        .into_iter()
        .collect();
    // With no colors and no texture the node's own material draws it.
    let material = (colored || !images.is_empty()).then(|| MaterialSource {
        texture: (!images.is_empty()).then_some(0),
        ..MaterialSource::plain(WHITE)
    });
    for part in &mut model.parts {
        part.material = material;
        part.transform = Z_UP;
    }
    Ok(source(model.parts, images, points.len()))
}

fn number(element: &DefaultElement, key: &str) -> Option<f32> {
    Some(match element.get(key)? {
        Property::Char(value) => f32::from(*value),
        Property::UChar(value) => f32::from(*value),
        Property::Short(value) => f32::from(*value),
        Property::UShort(value) => f32::from(*value),
        Property::Int(value) => value.lossy_convert(),
        Property::UInt(value) => value.lossy_convert(),
        Property::Float(value) => *value,
        Property::Double(value) => value.lossy_convert(),
        _ => return None,
    })
}

fn list(element: &DefaultElement, key: &str) -> Option<Vec<usize>> {
    let indices = |values: &[u32]| values.iter().map(|value| *value as usize).collect();
    Some(match element.get(key)? {
        Property::ListInt(values) => values.iter().filter_map(|value| usize::try_from(*value).ok()).collect(),
        Property::ListUInt(values) => indices(values),
        Property::ListShort(values) => {
            values.iter().filter_map(|value| usize::try_from(*value).ok()).collect()
        }
        Property::ListUShort(values) => values.iter().map(|value| usize::from(*value)).collect(),
        Property::ListUChar(values) => values.iter().map(|value| usize::from(*value)).collect(),
        Property::ListChar(values) => {
            values.iter().filter_map(|value| usize::try_from(*value).ok()).collect()
        }
        _ => return None,
    })
}

fn position(point: &DefaultElement) -> Vec3 {
    Vec3::new(
        number(point, "x").unwrap_or_default(),
        number(point, "y").unwrap_or_default(),
        number(point, "z").unwrap_or_default(),
    )
}

fn point_normal(point: &DefaultElement) -> Option<Vec3> {
    Some(Vec3::new(
        number(point, "nx")?,
        number(point, "ny")?,
        number(point, "nz")?,
    ))
}

/// The uv of PLY starts at the bottom, a glTF one at the top.
fn uv(point: &DefaultElement) -> Point {
    [("s", "t"), ("u", "v"), ("texture_u", "texture_v")]
        .into_iter()
        .find_map(|(u, v)| Some(Point::new(number(point, u)?, 1.0 - number(point, v)?)))
        .unwrap_or_default()
}

/// A channel of a vertex color, a byte as it is, a float from 0 to 1 as a
/// byte. Both are sRGB.
fn channel(point: &DefaultElement, key: &str) -> Option<u8> {
    match point.get(key)? {
        Property::UChar(value) => Some(*value),
        Property::Float(value) => Some((value.clamp(0.0, 1.0) * 255.0).round().lossy_convert()),
        _ => None,
    }
}

fn color(point: &DefaultElement) -> U8Color {
    let channel = |key| channel(point, key).unwrap_or(255);
    U8Color::rgba(
        channel("red"),
        channel("green"),
        channel("blue"),
        channel("alpha"),
    )
}
