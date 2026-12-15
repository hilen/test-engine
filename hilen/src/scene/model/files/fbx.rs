//! FBX and OBJ through ufbx, with the `.mtl` of an OBJ and the textures that
//! are not inside the file read through the files of the caller.

use std::{collections::HashMap, io::Cursor};

use anyhow::{Result, anyhow};
use log::warn;
use ufbx::{CoordinateAxes, FileFormat, LoadOpts, OpenFileCb, OpenFileInfo, Stream};

use super::{ModelFormat, file, source};
use crate::{
    gm::{
        LossyConvert,
        color::{Color, WHITE},
        flat::Point,
        volume::{Mat4, Vec3, Vec4, Vertex3D},
    },
    scene::model::{
        gltf_files::ModelFiles,
        material_source::MaterialSource,
        parse::{EmbeddedImage, ModelSource, PartSource},
        split::split_u16,
    },
};

/// The model and the meters of 1 unit, `None` for an OBJ, which names no
/// unit, ufbx reads it as 0.
pub(super) fn read(
    data: &[u8],
    name: &str,
    format: ModelFormat,
    files: ModelFiles,
) -> Result<(ModelSource, Option<f32>)> {
    let open = |path: &str, _: &OpenFileInfo| {
        file(files, path).map(|bytes| Stream::Read(Box::new(Cursor::new(bytes))))
    };
    let opts = LoadOpts {
        filename: name.into(),
        file_format: if format == ModelFormat::Obj {
            FileFormat::Obj
        } else {
            FileFormat::Fbx
        },
        load_external_files: true,
        ignore_missing_external_files: true,
        open_file_cb: OpenFileCb::Ref(&open),
        target_axes: CoordinateAxes::right_handed_y_up(),
        // Blender writes an OBJ y up, the file itself does not say.
        obj_axes: CoordinateAxes::right_handed_y_up(),
        generate_missing_normals: true,
        ..LoadOpts::default()
    };
    let scene = ufbx::load_memory(data, opts).map_err(|err| anyhow!("{name}: {}", err.description))?;

    let mut textures = Textures::new(name, files);
    let mut parts = vec![];
    let mut corners = vec![];
    let mut stored_vertices = 0;
    for node in &scene.nodes {
        let Some(mesh) = node.mesh.as_ref() else {
            continue;
        };
        stored_vertices += mesh.num_vertices;
        let transform = matrix(&node.geometry_to_world);
        // A mirroring transform turns the winding inside out, and back
        // faces are culled.
        let mirrored = transform.determinant() < 0.0;
        corners.resize(mesh.max_face_triangles * 3, 0);
        for part in &mesh.material_parts {
            let material = mesh
                .materials
                .get(part.index as usize)
                .map(|material| textures.material(material));
            let mut vertices = Vec::with_capacity(part.num_triangles * 3);
            for &face in &part.face_indices {
                let count = mesh.triangulate_face(&mut corners, mesh.faces[face as usize]) as usize;
                for triangle in corners[..count * 3].as_chunks::<3>().0 {
                    let [a, b, c] = *triangle;
                    let order = if mirrored { [a, c, b] } else { [a, b, c] };
                    vertices.extend(order.map(|index| vertex(mesh, index as usize)));
                }
            }
            let indices: Vec<usize> = (0..vertices.len()).collect();
            parts.extend(
                split_u16(vertices.len(), &indices)
                    .into_iter()
                    .map(|(sources, indices)| PartSource {
                        vertices: sources.iter().map(|&index| vertices[index]).collect(),
                        skin_vertices: None,
                        indices,
                        transform,
                        node: 0,
                        skin: None,
                        material,
                        smooth_colors: false,
                        flowing: false,
                    }),
            );
        }
    }

    let unit: f32 = scene.settings.unit_meters.lossy_convert();
    Ok((
        source(parts, textures.images, stored_vertices),
        (unit > 0.0).then_some(unit),
    ))
}

fn vertex(mesh: &ufbx::Mesh, index: usize) -> Vertex3D {
    let position = vec3(mesh.vertex_position[index]);
    let normal = if mesh.vertex_normal.exists {
        vec3(mesh.vertex_normal[index])
    } else {
        Vec3::ZERO
    };
    // The uv of FBX and OBJ starts at the bottom, a glTF one at the top.
    let uv = if mesh.vertex_uv.exists {
        let uv = mesh.vertex_uv[index];
        Point::new(
            uv.x.lossy_convert(),
            1.0 - LossyConvert::<f32>::lossy_convert(uv.y),
        )
    } else {
        Point::default()
    };
    Vertex3D::new(position, normal, uv)
}

/// The textures of the materials as pictures of the model, each read once.
struct Textures<'a> {
    name:   &'a str,
    files:  ModelFiles<'a>,
    images: Vec<EmbeddedImage>,
    /// The picture of each texture by its element id, `None` when it did
    /// not read.
    read:   HashMap<u32, Option<usize>>,
}

impl<'a> Textures<'a> {
    fn new(name: &'a str, files: ModelFiles<'a>) -> Self {
        Self {
            name,
            files,
            images: vec![],
            read: HashMap::new(),
        }
    }

    /// The base color, the roughness and the metalness ufbx gives for every
    /// shading model, the base color texture as a picture. A texture draws
    /// alone, the way Blender draws an imported one, so its color is white.
    fn material(&mut self, material: &ufbx::Material) -> MaterialSource {
        let pbr = &material.pbr;
        let texture = pbr
            .base_color
            .texture
            .as_ref()
            .filter(|_| pbr.base_color.texture_enabled)
            .and_then(|texture| self.picture(texture));
        let color = if texture.is_some() {
            WHITE
        } else {
            let base = pbr.base_color.value_vec4;
            let factor = if pbr.base_factor.has_value {
                pbr.base_factor.value_vec4.x
            } else {
                1.0
            };
            // The colors of FBX and OBJ are read as linear light, like glTF.
            Color::rgba(
                (base.x * factor).lossy_convert(),
                (base.y * factor).lossy_convert(),
                (base.z * factor).lossy_convert(),
                1.0,
            )
            .encoded()
        };
        MaterialSource {
            metallic: pbr.metalness.value_vec4.x.lossy_convert(),
            roughness: pbr.roughness.value_vec4.x.lossy_convert(),
            texture,
            ..MaterialSource::plain(color)
        }
    }

    fn picture(&mut self, texture: &ufbx::Texture) -> Option<usize> {
        if let Some(index) = self.read.get(&texture.element.element_id) {
            return *index;
        }
        let bytes = if texture.content.is_empty() {
            [
                &texture.filename,
                &texture.relative_filename,
                &texture.absolute_filename,
            ]
            .into_iter()
            .filter(|path| !path.is_empty())
            .find_map(|path| file(self.files, path))
        } else {
            Some(texture.content.to_vec())
        };
        let index = if let Some(bytes) = bytes {
            self.images.push(EmbeddedImage {
                name: format!("{}#{}", self.name, texture.element.name),
                bytes,
                levels: None,
            });
            Some(self.images.len() - 1)
        } else {
            warn!(
                "{}: texture {} is not next to it, its material draws without it",
                self.name, texture.filename
            );
            None
        };
        self.read.insert(texture.element.element_id, index);
        index
    }
}

fn vec3(value: ufbx::Vec3) -> Vec3 {
    Vec3::new(
        value.x.lossy_convert(),
        value.y.lossy_convert(),
        value.z.lossy_convert(),
    )
}

/// ufbx keeps the 3 rows of an affine matrix, column by column.
fn matrix(m: &ufbx::Matrix) -> Mat4 {
    let column = |x: f64, y: f64, z: f64, w: f32| {
        Vec4::new(x.lossy_convert(), y.lossy_convert(), z.lossy_convert(), w)
    };
    Mat4::from_cols(
        column(m.m00, m.m10, m.m20, 0.0),
        column(m.m01, m.m11, m.m21, 0.0),
        column(m.m02, m.m12, m.m22, 0.0),
        column(m.m03, m.m13, m.m23, 1.0),
    )
}
