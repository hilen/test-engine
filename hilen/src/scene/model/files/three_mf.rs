//! 3MF through threemf: the objects of the build with their components and
//! transforms, colored by the display color of their base material.

use std::{collections::HashMap, io::Cursor};

use anyhow::{Result, anyhow, ensure};
use threemf::model::{BaseMaterials, Object, Unit};

use super::{Z_UP, face_normal, source};
use crate::{
    gm::{
        LossyConvert,
        color::Color,
        flat::Point,
        volume::{Mat4, Vec3, Vec4, Vertex3D},
    },
    scene::model::{
        MeshData,
        code_mesh::{Colors, mesh_source},
        material_source::MaterialSource,
        parse::{ModelSource, PartSource},
    },
};

/// Components nest at most this deep, a deeper file is taken for a loop.
const MAX_DEPTH: usize = 64;

/// The model of a 3MF, z up as 3MF defines it, and the meters of its unit.
pub(super) fn read(data: &[u8], name: &str) -> Result<(ModelSource, Option<f32>)> {
    let models = threemf::read(Cursor::new(data)).map_err(|err| anyhow!("{name}: {err}"))?;
    let root = models.first().ok_or_else(|| anyhow!("{name}: the 3MF has no model"))?;
    // A component may name an object of another model part of the package.
    let mut objects = HashMap::new();
    for model in models.iter().rev() {
        objects.extend(model.resources.object.iter().map(|object| (object.id, object)));
    }
    let colors = colors(models.iter().flat_map(|model| model.resources.basematerials.iter().flatten()));

    let mut build = Build {
        name,
        objects: &objects,
        colors: &colors,
        parts: vec![],
        stored_vertices: 0,
    };
    for item in &root.build.item {
        build.object(item.objectid, Z_UP * transform(item.transform), 0)?;
    }
    Ok((
        source(build.parts, vec![], build.stored_vertices),
        Some(meters(&root.unit)),
    ))
}

struct Build<'a> {
    name:            &'a str,
    objects:         &'a HashMap<usize, &'a Object>,
    colors:          &'a HashMap<(usize, usize), Color>,
    parts:           Vec<PartSource>,
    /// The vertex lists of the meshes placed so far.
    stored_vertices: usize,
}

impl Build<'_> {
    fn object(&mut self, id: usize, transform: Mat4, depth: usize) -> Result<()> {
        ensure!(
            depth < MAX_DEPTH,
            "{}: components nest deeper than {MAX_DEPTH}",
            self.name
        );
        let object = self
            .objects
            .get(&id)
            .ok_or_else(|| anyhow!("{}: the build names object {id}, which the file lacks", self.name))?;
        if let Some(mesh) = &object.mesh {
            self.mesh(object, mesh, transform)?;
        }
        for component in object.components.iter().flat_map(|components| &components.component) {
            self.object(
                component.objectid,
                transform * self::transform(component.transform),
                depth + 1,
            )?;
        }
        Ok(())
    }

    /// The triangles of `mesh`, each with 3 vertices of its own and its
    /// face normal.
    fn mesh(&mut self, object: &Object, mesh: &threemf::Mesh, transform: Mat4) -> Result<()> {
        let points: Vec<Vec3> = mesh
            .vertices
            .vertex
            .iter()
            .map(|vertex| {
                Vec3::new(
                    vertex.x.lossy_convert(),
                    vertex.y.lossy_convert(),
                    vertex.z.lossy_convert(),
                )
            })
            .collect();
        self.stored_vertices += points.len();
        let mut vertices = Vec::with_capacity(mesh.triangles.triangle.len() * 3);
        for triangle in &mesh.triangles.triangle {
            let corners = [triangle.v1, triangle.v2, triangle.v3].map(|index| points.get(index).copied());
            let [Some(a), Some(b), Some(c)] = corners else {
                return Err(anyhow!(
                    "{}: object {} names a vertex past its {}",
                    self.name,
                    object.id,
                    points.len()
                ));
            };
            let normal = face_normal([a, b, c]);
            vertices.extend([a, b, c].map(|point| Vertex3D::new(point, normal, Point::default())));
        }
        let color = object.pid.zip(object.pindex).and_then(|key| self.colors.get(&key).copied());
        let mut model = mesh_source(
            MeshData {
                indices: (0..u32::try_from(vertices.len())?).collect(),
                vertices,
            },
            Colors::Flat,
        );
        for mut part in model.parts.drain(..) {
            part.transform = transform;
            part.material = color.map(MaterialSource::plain);
            self.parts.push(part);
        }
        Ok(())
    }
}

/// The display color of every base, by the id of its group and its index.
fn colors<'a>(groups: impl Iterator<Item = &'a BaseMaterials>) -> HashMap<(usize, usize), Color> {
    groups
        .flat_map(|group| {
            group.base.iter().enumerate().filter_map(move |(index, base)| {
                Some(((group.id, index), display_color(&base.displaycolor)?))
            })
        })
        .collect()
}

/// `#RRGGBB` or `#RRGGBBAA` in sRGB, `None` for anything else.
fn display_color(text: &str) -> Option<Color> {
    let digits = text.strip_prefix('#')?;
    ((digits.len() == 6 || digits.len() == 8) && digits.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| Color::hex(text))
}

/// The 12 numbers of a 3MF transform, the 4 rows of a matrix that turns a
/// point as a row, so each 3 of them are a column here.
fn transform(numbers: Option<[f64; 12]>) -> Mat4 {
    numbers.map_or(Mat4::IDENTITY, |m| {
        let column = |at: usize, w: f32| {
            Vec4::new(
                m[at].lossy_convert(),
                m[at + 1].lossy_convert(),
                m[at + 2].lossy_convert(),
                w,
            )
        };
        Mat4::from_cols(column(0, 0.0), column(3, 0.0), column(6, 0.0), column(9, 1.0))
    })
}

fn meters(unit: &Unit) -> f32 {
    match unit {
        Unit::Micron => 1e-6,
        Unit::Millimeter => 1e-3,
        Unit::Centimeter => 1e-2,
        Unit::Inch => 0.0254,
        Unit::Foot => 0.3048,
        Unit::Meter => 1.0,
    }
}
