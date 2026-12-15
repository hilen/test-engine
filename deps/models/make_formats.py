# Builds the fixture of the model file readers from scratch and writes it as
# FBX, OBJ, glTF, PLY, STL and 3MF into the folder given after `--`:
#
#   blender --background --python deps/models/make_formats.py -- assets/models/formats
#
# The meshopt copy comes from the glTF, in assets/models/formats:
#
#   npx -y gltfpack -i formats.gltf -o formats_meshopt.glb -cc -noq
#
# 2 cubes 2 m wide stand on the ground, z from 0 to 2 in Blender, y up in the
# engine. Red at x -2 has a plain material and red vertex colors, Checker at
# x 2 takes its base color from a 2 by 2 green texture and has white vertex
# colors. The glTF keeps its buffer and texture in files of their own, the
# OBJ its .mtl and texture, the FBX embeds the texture. Blender has no 3MF
# writer, so the 3MF is written here: in centimeters, Red colored through a
# base material and Checker with no color.

import sys
import zipfile
from pathlib import Path
from typing import TYPE_CHECKING, Final
from xml.sax.saxutils import quoteattr

import bpy

if TYPE_CHECKING:
    from mathutils import Matrix, Vector

# Linear light, what glTF, FBX and the .mtl carry.
RED: Final = (0.8, 0.05, 0.05, 1.0)
GREEN: Final = (0.0, 1.0, 0.0, 1.0)
# sRGB, what PLY vertex colors and a 3MF display color carry.
RED_SRGB: Final = (1.0, 0.0, 0.0, 1.0)
WHITE_SRGB: Final = (1.0, 1.0, 1.0, 1.0)
DISPLAY_RED: Final = "#CC2222FF"
CENTIMETERS: Final = 100.0

# A unit cube around the origin, each quad counter clockwise seen from
# outside.
CORNERS: Final = (
    (-1.0, -1.0, -1.0),
    (1.0, -1.0, -1.0),
    (1.0, 1.0, -1.0),
    (-1.0, 1.0, -1.0),
    (-1.0, -1.0, 1.0),
    (1.0, -1.0, 1.0),
    (1.0, 1.0, 1.0),
    (-1.0, 1.0, 1.0),
)
QUADS: Final = (
    (0, 3, 2, 1),
    (4, 5, 6, 7),
    (0, 1, 5, 4),
    (1, 2, 6, 5),
    (2, 3, 7, 6),
    (3, 0, 4, 7),
)
QUAD_UV: Final = ((0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0))


def present[T](value: T | None, what: str) -> T:
    if value is None:
        msg = f"{what} is missing"
        raise ValueError(msg)
    return value


def new_node[T: bpy.types.Node](tree: bpy.types.ShaderNodeTree, kind: type[T]) -> T:
    node = tree.nodes.new(kind.__name__)
    if not isinstance(node, kind):
        msg = f"{kind.__name__} made a {type(node).__name__}"
        raise TypeError(msg)
    return node


def principled(tree: bpy.types.ShaderNodeTree) -> bpy.types.ShaderNodeBsdfPrincipled:
    node = tree.nodes["Principled BSDF"]
    if not isinstance(node, bpy.types.ShaderNodeBsdfPrincipled):
        msg = f"Principled BSDF is a {type(node).__name__}"
        raise TypeError(msg)
    return node


def plain_material(name: str) -> bpy.types.Material:
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    bsdf = present(principled(present(mat.node_tree, "node tree")).inputs, "BSDF inputs")
    bsdf["Base Color"].default_value[:] = RED
    return mat


def textured_material(name: str, folder: Path) -> bpy.types.Material:
    image = bpy.data.images.new("checker", 2, 2, alpha=False)
    image.pixels[:] = GREEN * 4
    image.filepath_raw = str(folder / "checker.png")
    image.file_format = "PNG"
    image.save()
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    tree = present(mat.node_tree, "node tree")
    texture = new_node(tree, bpy.types.ShaderNodeTexImage)
    texture.image = image
    tree.links.new(
        present(texture.outputs, "texture outputs")["Color"],
        present(principled(tree).inputs, "BSDF inputs")["Base Color"],
    )
    return mat


def cube(
    name: str, x: float, mat: bpy.types.Material, color: tuple[float, ...]
) -> bpy.types.Object:
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(list(CORNERS), [], [list(quad) for quad in QUADS])
    uv = mesh.uv_layers.new(name="UVMap")
    for index, loop in enumerate(uv.data):
        loop.uv = QUAD_UV[index % 4]
    colors = mesh.color_attributes.new(name="Color", type="BYTE_COLOR", domain="POINT")
    if not isinstance(colors, bpy.types.ByteColorAttribute):
        msg = f"the color attribute is a {type(colors).__name__}"
        raise TypeError(msg)
    for point in colors.data:
        point.color_srgb = color
    mesh.materials.append(mat)
    obj = bpy.data.objects.new(name, mesh)
    obj.location = (x, 0.0, 1.0)
    present(bpy.context.scene, "scene").collection.objects.link(obj)
    return obj


def mesh_xml(obj: bpy.types.Object) -> str:
    mesh = present(obj.data, "mesh")
    if not isinstance(mesh, bpy.types.Mesh):
        msg = f"{obj.name} holds a {type(mesh).__name__}"
        raise TypeError(msg)
    mesh.calc_loop_triangles()
    world: Matrix = obj.matrix_world
    vertices = []
    for vertex in mesh.vertices:
        at: Vector = world @ vertex.co
        x, y, z = (axis * CENTIMETERS for axis in at)
        vertices.append(f'<vertex x="{x:g}" y="{y:g}" z="{z:g}"/>')
    triangles = [
        f'<triangle v1="{a}" v2="{b}" v3="{c}"/>'
        for a, b, c in (triangle.vertices for triangle in mesh.loop_triangles)
    ]
    vertex_xml = "".join(vertices)
    triangle_xml = "".join(triangles)
    return f"<mesh><vertices>{vertex_xml}</vertices><triangles>{triangle_xml}</triangles></mesh>"


def write_3mf(path: Path, red: bpy.types.Object, checker: bpy.types.Object):
    model = (
        '<?xml version="1.0" encoding="UTF-8"?>'
        '<model unit="centimeter" xml:lang="en-US" '
        'xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">'
        "<resources>"
        '<basematerials id="1">'
        f'<base name="Red" displaycolor={quoteattr(DISPLAY_RED)}/>'
        "</basematerials>"
        f'<object id="2" type="model" pid="1" pindex="0">{mesh_xml(red)}</object>'
        f'<object id="3" type="model">{mesh_xml(checker)}</object>'
        "</resources>"
        '<build><item objectid="2"/><item objectid="3"/></build>'
        "</model>"
    )
    types = (
        '<?xml version="1.0" encoding="UTF-8"?>'
        '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
        '<Default Extension="rels" '
        'ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
        '<Default Extension="model" '
        'ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>'
        "</Types>"
    )
    rels = (
        '<?xml version="1.0" encoding="UTF-8"?>'
        '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        '<Relationship Target="/3D/3dmodel.model" Id="rel0" '
        'Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>'
        "</Relationships>"
    )
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as package:
        package.writestr("[Content_Types].xml", types)
        package.writestr("_rels/.rels", rels)
        package.writestr("3D/3dmodel.model", model)


def main():
    folder = Path(sys.argv[sys.argv.index("--") + 1]).resolve()
    folder.mkdir(parents=True, exist_ok=True)
    bpy.ops.wm.read_factory_settings(use_empty=True)

    red = cube("Red", -2.0, plain_material("Red"), RED_SRGB)
    checker = cube("Checker", 2.0, textured_material("Checker", folder), WHITE_SRGB)
    present(bpy.context.view_layer, "view layer").update()

    bpy.ops.export_scene.fbx(
        filepath=str(folder / "formats.fbx"), path_mode="COPY", embed_textures=True
    )
    bpy.ops.wm.obj_export(filepath=str(folder / "formats.obj"), path_mode="COPY")
    bpy.ops.export_scene.gltf(filepath=str(folder / "formats.gltf"), export_format="GLTF_SEPARATE")
    bpy.ops.wm.ply_export(filepath=str(folder / "formats.ply"), export_colors="SRGB")
    bpy.ops.wm.stl_export(filepath=str(folder / "formats.stl"))
    write_3mf(folder / "formats.3mf", red, checker)
    for path in sorted(folder.iterdir()):
        print("WROTE", path.name, path.stat().st_size)


if __name__ == "__main__":
    main()
