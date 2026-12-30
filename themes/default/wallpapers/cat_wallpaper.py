#!/usr/bin/env python3
"""Renders cat.jpg, One row's own picture: a streetlamp throws a window, a
plant and a cat on the sill onto the wall opposite.

Original artwork: every shape is made here (the cat's outline, drawn for this
project, is in cat_wallpaper.json). No photo, texture or model from anywhere.

Usage: blender -b -P themes/default/wallpapers/cat_wallpaper.py -- out.png [percent]
Needs Blender 5.2; renders on the processor. Save the 1920x1080 PNG as
cat.jpg (quality 90).
"""
import json
import math
import random
import sys
from pathlib import Path
import bpy
from mathutils import Vector
args = sys.argv[sys.argv.index('--') + 1:]
out = str(Path(args[0]).resolve())
share = int(args[1]) if len(args) > 1 else 100
bpy.ops.wm.read_factory_settings(use_empty=True)
S = bpy.context.scene
S.render.engine = 'CYCLES'
S.cycles.device = 'CPU'
S.cycles.samples = 48
S.cycles.use_denoising = True
(S.render.resolution_x, S.render.resolution_y, S.render.resolution_percentage) = (1920, 1080, share)
S.view_settings.view_transform = 'AgX'
S.view_settings.look = 'None'

def link(o):
    bpy.context.collection.objects.link(o)
    return o

def poly(name, pts, y):
    m = bpy.data.meshes.new(name)
    m.from_pydata([(p[0], y, p[1]) for p in pts], [], [list(range(len(pts)))])
    m.update()
    o = link(bpy.data.objects.new(name, m))
    o.visible_camera = False
    o.data.materials.append(black)
    return o
black = bpy.data.materials.new('black')
black.use_nodes = True
b = next((n for n in black.node_tree.nodes if n.type == 'BSDF_PRINCIPLED'))
b.inputs['Base Color'].default_value = (0.02, 0.02, 0.02, 1)
b.inputs['Roughness'].default_value = 1
bpy.ops.mesh.primitive_plane_add(size=60, rotation=(math.pi / 2, 0, 0))
w = bpy.context.object
m = bpy.data.materials.new('plaster')
m.use_nodes = True
nt = m.node_tree
P = next((n for n in nt.nodes if n.type == 'BSDF_PRINCIPLED'))
P.inputs['Roughness'].default_value = 0.85
P.inputs['Base Color'].default_value = (0.42, 0.4, 0.38, 1)
tc = nt.nodes.new('ShaderNodeTexCoord')


# The plaster: three sizes of bumps over an uneven grey.
def noise(s, d, r=0.55):
    n = nt.nodes.new('ShaderNodeTexNoise')
    n.inputs['Scale'].default_value = s
    n.inputs['Detail'].default_value = d
    n.inputs['Roughness'].default_value = r
    nt.links.new(tc.outputs['Object'], n.inputs['Vector'])
    return n
prev = None
for (s, d, st, dist) in ((0.55, 3, 0.5, 0.1), (6, 5, 0.35, 0.02), (38, 3, 0.3, 0.004)):
    n = noise(s, d)
    bp = nt.nodes.new('ShaderNodeBump')
    bp.inputs['Strength'].default_value = st
    bp.inputs['Distance'].default_value = dist
    nt.links.new(n.outputs['Fac'] if 'Fac' in n.outputs else n.outputs[0], bp.inputs['Height'])
    if prev:
        nt.links.new(prev.outputs[0], bp.inputs['Normal'])
    prev = bp
nt.links.new(prev.outputs[0], P.inputs['Normal'])
n = noise(1.3, 8, 0.7)
r = nt.nodes.new('ShaderNodeMapRange')
nt.links.new(n.outputs[0], r.inputs[0])
r.inputs[1].default_value = 0.3
r.inputs[2].default_value = 0.7
r.inputs[3].default_value = 0.37
r.inputs[4].default_value = 0.45
nt.links.new(r.outputs[0], P.inputs['Base Color'])
w.data.materials.append(m)

# The camera: 1 unit is 100 px, moved so the cat stands left of the weather.
cd = bpy.data.cameras.new('c')
cd.type = 'ORTHO'
cd.ortho_scale = 19.2
c = link(bpy.data.objects.new('c', cd))
c.location = (3.75, -20, 0)
c.rotation_euler = (math.pi / 2, 0, 0)
S.camera = c
G = -5.0
W = json.loads(Path(__file__).with_suffix('.json').read_text())
px = lambda x, y: ((x - 960) / 100, (540 - y) / 100)


# Where a shape lands on the wall: leaning, as in light from low on the left.
def sk(x, z, ox=1.6, oz=1.5):
    (dx, dz) = (x - ox, z - oz)
    return (ox + dx * 1.0 + dz * 0.22, oz + dz * 1.0 + dx * 0.13 + dx * dz * 0.012)

# The streetlamp.
sun = bpy.data.lights.new('street', 'SUN')
sun.energy = 2.7
sun.angle = math.radians(1.7)
sun.color = (1, 0.62, 0.3)
so = link(bpy.data.objects.new('street', sun))
d = Vector((0.42, 1, 0.1)).normalized()
so.rotation_euler = d.to_track_quat('-Z', 'Y').to_euler()
off = Vector((d.x / d.y, 0, d.z / d.y)) * G


# A black card between the lamp and the wall whose shadow has this shape.
def cast(name, pts, y=G, skew=True):
    k = y / G
    q = []
    for (x, z) in pts:
        if skew:
            (x, z) = sk(x, z)
        q.append((x + off.x * k, z + off.z * k))
    return poly(name, q, y)

def rect(n, x0, y0, x1, y1):
    p = []
    for ((ax, ay), (bx, by)) in zip([(x0, y0), (x1, y0), (x1, y1), (x0, y1)], [(x1, y0), (x1, y1), (x0, y1), (x0, y0)]):
        for i in range(12):
            t = i / 12
            p.append(px(ax + (bx - ax) * t, ay + (by - ay) * t))
    return cast(n, p)

# The window, in wall pixels.
(L, T, R, B) = (800, -90, 1590, 470)
rect('l', -3500, -3500, L, 3500)
rect('r', R, -3500, 4500, 3500)
rect('t', L - 5, -3500, R + 5, T)
rect('b', L - 5, B, R + 5, 3500)
mid = (L + R) / 2
rect('m', mid - 17, T, mid + 17, B)
rect('h', L, 150, R, 168)
for x in ((L + mid) / 2, (R + mid) / 2):
    rect('v', x - 6, T, x + 6, B)
cast('cat', [px(1085 + (x - 50) * W['s'], B + 6 - (160 - y) * W['s']) for (x, y) in W['cat']])

# A plant on the sill, a little closer to the glass (softer).
random.seed(4)
px0 = 1452
cast('pot', [px(px0 - 44, B - 88), px(px0 + 44, B - 88), px(px0 + 34, B + 6), px(px0 - 34, B + 6)])
cast('rim', [px(px0 - 50, B - 100), px(px0 + 50, B - 100), px(px0 + 50, B - 82), px(px0 - 50, B - 82)])
for i in range(15):
    an = math.radians(-90 + (-68 + i * 9.7) + random.uniform(-5, 5))
    ln = random.uniform(120, 265)
    bend = random.uniform(-0.5, 0.5) + (an + math.pi / 2) * 0.55
    p = []
    (x, y, t) = (px0 + random.uniform(-18, 18), B - 92, an)
    mid_ = []
    for k in range(17):
        mid_.append((x, y, t))
        t += bend / 17
        x += math.cos(t) * ln / 16
        y += math.sin(t) * ln / 16
    wd = random.uniform(12, 18)
    Lp = []
    Rp = []
    for (k, (x, y, t)) in enumerate(mid_):
        h = wd * math.sin(math.pi * min(1, k / 16 * 0.93 + 0.07)) ** 0.8
        Lp.append(px(x - math.sin(t) * h, y + math.cos(t) * h))
        Rp.append(px(x + math.sin(t) * h, y - math.cos(t) * h))
    cast('leaf%d' % i, Lp + Rp[::-1], y=G - 0.02 * i - 0.1)


# The room's own dusk: weak cool light from below, so the top left stays dark.
def area(n, loc, tgt, e, col, size):
    l = bpy.data.lights.new(n, 'AREA')
    l.energy = e
    l.color = col
    l.size = size
    o = link(bpy.data.objects.new(n, l))
    o.location = loc
    o.rotation_euler = (Vector(tgt) - Vector(loc)).to_track_quat('-Z', 'Y').to_euler()
    o.visible_camera = False
area('dusk', (12, -4.6, -3), (3, 0, 1), 110, (0.3, 0.42, 0.85), 5)
area('fill', (-3, -4.7, -8), (-1, 0, 0), 95, (0.32, 0.4, 0.8), 6)
S.render.image_settings.file_format = 'PNG'
S.render.filepath = out
bpy.ops.render.render(write_still=True)
