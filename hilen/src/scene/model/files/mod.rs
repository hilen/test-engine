//! Model files of every format the engine reads, made into a
//! `PreparedMesh`.

mod fbx;
mod ply;
#[cfg(test)]
mod tests;
mod three_mf;

use std::{fs, path::Path};

use anyhow::{Result, anyhow};

use super::{
    MeshData, PreparedMesh,
    code_mesh::{Colors, mesh_source},
    gltf_files::ModelFiles,
    images, merge,
    parse::{EmbeddedImage, ModelSource, PartSource, parse_gltf},
};
use crate::gm::volume::{Bounds, Mat4, Vec3, Vec4};

/// A model file format, known by the ending of the file name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelFormat {
    Glb,
    Gltf,
    Fbx,
    Obj,
    Ply,
    Stl,
    ThreeMf,
}

impl ModelFormat {
    /// The ending of every format, for the filter of an open dialog.
    pub const EXTENSIONS: [&'static str; 7] = ["glb", "gltf", "fbx", "obj", "ply", "stl", "3mf"];

    /// The format of a file called `name`, by its ending in any case.
    pub fn of(name: &str) -> Option<Self> {
        let (_, extension) = name.rsplit_once('.')?;
        match extension.to_ascii_lowercase().as_str() {
            "glb" => Some(Self::Glb),
            "gltf" => Some(Self::Gltf),
            "fbx" => Some(Self::Fbx),
            "obj" => Some(Self::Obj),
            "ply" => Some(Self::Ply),
            "stl" => Some(Self::Stl),
            "3mf" => Some(Self::ThreeMf),
            _ => None,
        }
    }
}

/// A model file made ready to upload with `Model::from_prepared`.
pub struct ModelFile {
    pub mesh:        PreparedMesh,
    /// How many meters 1 unit of the file is. `None` for a format that names
    /// no unit, STL, OBJ and PLY.
    pub unit_meters: Option<f32>,
}

impl PreparedMesh {
    /// A model file of any `ModelFormat`, picked by the ending of `name`,
    /// turned y up like a glTF. STL, PLY and 3MF are taken as z up, the
    /// way Blender writes them and 3MF defines it. `files` reads a file the
    /// model names, like the `.mtl` of an OBJ, a texture or the buffer of a
    /// `.gltf`, by its path from the folder of the model. A missing texture
    /// or `.mtl` leaves its look out, a missing buffer is an error. Any
    /// thread.
    pub fn from_model_file(data: &[u8], name: &str, files: ModelFiles) -> Result<ModelFile> {
        let format =
            ModelFormat::of(name).ok_or_else(|| anyhow!("{name}: no model format has this ending"))?;
        let (source, unit_meters) = match format {
            ModelFormat::Glb | ModelFormat::Gltf => (
                parse_gltf(data, name, Some(&|path: &str| file(files, path)))?,
                Some(1.0),
            ),
            ModelFormat::Fbx | ModelFormat::Obj => fbx::read(data, name, format, files)?,
            ModelFormat::Ply => (ply::read(data, name, files)?, None),
            ModelFormat::Stl => (z_up_mesh(MeshData::from_stl(data)?, Colors::Flat), None),
            ModelFormat::ThreeMf => three_mf::read(data, name)?,
        };
        let mut source = merge::static_parts(source);
        images::decode(&mut source);
        Ok(ModelFile {
            mesh: Self(source),
            unit_meters,
        })
    }

    /// Puts each picture of `pictures` in place of the model's picture at
    /// its index and decodes it, KTX2, png or jpeg bytes. A game often ships
    /// the textures of a model apart from it, like the KTX2 twins of
    /// inferno. Any thread.
    pub fn replace_images(&mut self, pictures: Vec<(usize, Vec<u8>)>) -> Result<()> {
        let count = self.0.images.len();
        for (index, bytes) in pictures {
            let image = self
                .0
                .images
                .get_mut(index)
                .ok_or_else(|| anyhow!("the model has {count} pictures, no picture {index}"))?;
            image.bytes = bytes;
            image.levels = None;
        }
        images::decode(&mut self.0);
        Ok(())
    }

    /// `from_model_file` of a file on disk, the files it names read from
    /// its folder. A browser has no files, there it is an error.
    pub fn read_model_file(path: &Path) -> Result<ModelFile> {
        let data = fs::read(path).map_err(|err| anyhow!("{}: {err}", path.display()))?;
        let folder = path.parent().unwrap_or_else(|| Path::new(""));
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        Self::from_model_file(&data, &name, &|file| fs::read(folder.join(file)).ok())
    }
}

/// A file the model names, by its path, else by its name alone. A model
/// often names a texture by a full path on the machine it was made on,
/// while the texture lies next to it.
fn file(files: ModelFiles, path: &str) -> Option<Vec<u8>> {
    let path = path.strip_prefix("./").unwrap_or(path);
    files(path).or_else(|| {
        let name = path.rsplit(['/', '\\']).next()?;
        if name == path { None } else { files(name) }
    })
}

/// A quarter turn about x that takes z up to y up and keeps the winding.
const Z_UP: Mat4 = Mat4::from_cols(Vec4::X, Vec4::NEG_Z, Vec4::Y, Vec4::W);

/// The parts of a z up triangle mesh, turned y up.
fn z_up_mesh(mesh: MeshData, colors: Colors) -> ModelSource {
    let mut source = mesh_source(mesh, colors);
    for part in &mut source.parts {
        part.transform = Z_UP * part.transform;
    }
    source.bounds = bounds(&source.parts);
    source
}

/// A static model of `parts`, each at its place by its transform, from a
/// file that stores `stored_vertices`.
fn source(parts: Vec<PartSource>, images: Vec<EmbeddedImage>, stored_vertices: usize) -> ModelSource {
    ModelSource {
        bounds: bounds(&parts),
        parts,
        images,
        rig: None,
        rest_joints: vec![],
        picking: true,
        triangles: None,
        stored_vertices,
    }
}

fn bounds(parts: &[PartSource]) -> Bounds {
    Bounds::of_points(
        parts
            .iter()
            .flat_map(|part| part.vertices.iter().map(|vertex| part.transform.transform_point3(vertex.pos))),
    )
}

/// The normal of a triangle wound counter clockwise seen from outside.
fn face_normal([a, b, c]: [Vec3; 3]) -> Vec3 {
    (b - a).cross(c - a).normalize_or_zero()
}
