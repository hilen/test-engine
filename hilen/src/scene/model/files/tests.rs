//! The fixture of `deps/models/make_formats.py` in every format: 2 cubes
//! 2 m wide on the ground, Red at x -2 and Checker at x 2.

use std::{fs, path::PathBuf};

use super::{ModelFile, ModelFormat, file};
use crate::{
    gm::{
        color::{Color, U8Color, WHITE},
        volume::Vec3,
    },
    scene::{
        PreparedMesh,
        model::{material_source::MaterialSource, parse::ModelSource},
    },
};

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/models/formats")
}

fn read(name: &str) -> ModelFile {
    PreparedMesh::read_model_file(&folder().join(name)).unwrap_or_else(|err| panic!("{name}: {err:#}"))
}

/// The box of the model in meters.
fn bounds_in_meters(file: &ModelFile) -> (Vec3, Vec3) {
    let scale = file.unit_meters.unwrap_or(1.0);
    (file.mesh.0.bounds.min * scale, file.mesh.0.bounds.max * scale)
}

fn assert_near(actual: Vec3, expected: Vec3, what: &str) {
    assert!(
        (actual - expected).abs().max_element() < 1e-3,
        "{what}: {actual} is not {expected}"
    );
}

/// Both cubes stand on the ground, y up, whatever axes the file had.
fn assert_cubes_stand_y_up(file: &ModelFile, name: &str) {
    let (min, max) = bounds_in_meters(file);
    assert_near(min, Vec3::new(-3.0, 0.0, -1.0), name);
    assert_near(max, Vec3::new(3.0, 2.0, 1.0), name);
}

fn materials(source: &ModelSource) -> Vec<Option<MaterialSource>> {
    source.parts.iter().map(|part| part.material).collect()
}

fn assert_color_near(actual: Color, expected: Color, name: &str) {
    let difference = [
        actual.r - expected.r,
        actual.g - expected.g,
        actual.b - expected.b,
    ]
    .map(f32::abs)
    .into_iter()
    .fold(0.0, f32::max);
    assert!(difference < 0.01, "{name}: {actual:?} is not {expected:?}");
}

/// Red keeps its linear 0.8, 0.05, 0.05 and Checker draws its texture alone.
fn assert_red_and_checker(file: &ModelFile, name: &str) {
    let source = &file.mesh.0;
    assert_eq!(source.images.len(), 1, "{name}: the checker texture");
    let materials = materials(source);
    let red = materials
        .iter()
        .flatten()
        .find(|material| material.texture.is_none())
        .unwrap_or_else(|| panic!("{name}: no plain material"));
    assert_color_near(red.color, Color::rgba(0.8, 0.05, 0.05, 1.0).encoded(), name);
    let checker = materials
        .iter()
        .flatten()
        .find(|material| material.texture == Some(0))
        .unwrap_or_else(|| panic!("{name}: no textured material"));
    assert_color_near(checker.color, WHITE, name);
}

#[test]
fn every_ending_has_its_format() {
    for extension in ModelFormat::EXTENSIONS {
        assert!(
            ModelFormat::of(&format!("a.{extension}")).is_some(),
            "{extension}"
        );
    }
    assert_eq!(ModelFormat::of("Tree.FBX"), Some(ModelFormat::Fbx));
    assert_eq!(ModelFormat::of("notes.txt"), None);
    assert_eq!(ModelFormat::of("obj"), None);
}

#[test]
fn fbx_reads_its_unit_its_materials_and_its_embedded_texture() {
    let file = read("formats.fbx");
    assert!(file.unit_meters.is_some(), "an FBX names its unit");
    assert_cubes_stand_y_up(&file, "formats.fbx");
    assert_red_and_checker(&file, "formats.fbx");
}

#[test]
fn obj_reads_its_mtl_and_the_texture_next_to_it() {
    let file = read("formats.obj");
    assert_eq!(file.unit_meters, None);
    assert_cubes_stand_y_up(&file, "formats.obj");
    assert_red_and_checker(&file, "formats.obj");
}

#[test]
fn gltf_reads_its_buffer_and_texture_files() {
    let file = read("formats.gltf");
    assert_eq!(file.unit_meters, Some(1.0));
    assert_cubes_stand_y_up(&file, "formats.gltf");
    assert_red_and_checker(&file, "formats.gltf");
}

// gltfpack wrote it from formats.gltf in the 2 codecs of the inferno models.
#[test]
fn a_glb_in_meshopt_compression_decodes_its_meshes() {
    let file = read("formats_meshopt.glb");
    assert_eq!(file.unit_meters, Some(1.0));
    assert_cubes_stand_y_up(&file, "formats_meshopt.glb");
    assert_red_and_checker(&file, "formats_meshopt.glb");
}

#[test]
fn ply_turns_z_up_and_keeps_its_vertex_colors() {
    let file = read("formats.ply");
    assert_eq!(file.unit_meters, None);
    assert_cubes_stand_y_up(&file, "formats.ply");
    let source = &file.mesh.0;
    assert!(source.parts.iter().all(|part| part.smooth_colors && part.material.is_some()));
    // Blender writes the red of the fixture as the byte 254.
    let red = U8Color::rgba(254, 0, 0, 255);
    let colors: Vec<U8Color> = source
        .parts
        .iter()
        .flat_map(|part| &part.vertices)
        // A merged part has its vertices at their place in the model.
        .filter(|vertex| vertex.pos.x < 0.0)
        .map(|vertex| vertex.color)
        .collect();
    assert!(!colors.is_empty() && colors.iter().all(|color| *color == red));
}

#[test]
fn stl_turns_z_up_and_takes_the_color_of_its_node() {
    let file = read("formats.stl");
    assert_eq!(file.unit_meters, None);
    assert_cubes_stand_y_up(&file, "formats.stl");
    assert!(materials(&file.mesh.0).iter().all(Option::is_none));
}

#[test]
fn three_mf_reads_its_unit_and_the_color_of_its_base_material() {
    let file = read("formats.3mf");
    assert_eq!(file.unit_meters, Some(0.01));
    assert_cubes_stand_y_up(&file, "formats.3mf");
    let materials = materials(&file.mesh.0);
    let colored: Vec<_> = materials.iter().flatten().collect();
    assert_eq!(colored.len(), 1, "only Red has a base material");
    assert_eq!(colored[0].color, Color::hex("#CC2222FF"));
    assert!(
        materials.iter().any(Option::is_none),
        "Checker takes the node's color"
    );
}

// A cube of the fixture is 8 corners in FBX, OBJ and 3MF, 20 in the PLY
// and 24 in glTF, which splits them by normal and uv.
#[test]
fn every_reader_counts_the_vertices_its_file_stores() {
    for (name, stored) in [
        ("formats.fbx", 16),
        ("formats.obj", 16),
        ("formats.gltf", 48),
        ("formats_meshopt.glb", 48),
        ("formats.ply", 40),
        ("formats.stl", 72),
        ("formats.3mf", 16),
    ] {
        assert_eq!(read(name).mesh.stored_vertex_count(), stored, "{name}");
    }
}

// Every reader but glTF gives each of the 24 triangles 3 corners of its own.
#[test]
fn the_gpu_gets_the_vertices_of_the_parts() {
    for (name, drawn) in [
        ("formats.fbx", 72),
        ("formats.obj", 72),
        ("formats.gltf", 48),
        ("formats_meshopt.glb", 48),
        ("formats.ply", 72),
        ("formats.stl", 72),
        ("formats.3mf", 72),
    ] {
        assert_eq!(read(name).mesh.vertex_count(), drawn, "{name}");
    }
}

#[test]
fn a_gltf_without_its_buffer_file_is_an_error() {
    let data = fs::read(folder().join("formats.gltf")).unwrap();
    let result = PreparedMesh::from_model_file(&data, "formats.gltf", &|_| None);
    assert!(result.is_err());
}

#[test]
fn an_unknown_ending_is_an_error() {
    assert!(PreparedMesh::from_model_file(b"", "notes.txt", &|_| None).is_err());
}

#[test]
fn a_full_path_of_another_machine_finds_the_file_by_its_name() {
    let files = |path: &str| (path == "checker.png").then(|| vec![1]);
    assert_eq!(
        file(&files, "C:\\Users\\art\\textures\\checker.png"),
        Some(vec![1])
    );
    assert_eq!(file(&files, "/home/art/checker.png"), Some(vec![1]));
    assert_eq!(file(&files, "./checker.png"), Some(vec![1]));
    assert_eq!(file(&files, "other.png"), None);
}
