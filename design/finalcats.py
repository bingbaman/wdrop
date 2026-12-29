# SPDX-License-Identifier: GPL-3.0-only
import bpy as b, bmesh, sys, math, os
from mathutils import Vector
from math import sin,cos,pi,radians
from pathlib import Path
argv=sys.argv[sys.argv.index('--')+1:]
out=Path(argv[0]).resolve();out.mkdir(exist_ok=True,parents=True)
res=int(argv[1]);samples=int(argv[2])
b.ops.wm.read_factory_settings(use_empty=True)
s=b.context.scene
s.name="HUA Drop  •  01 / 02 / 03"
s.render.engine='CYCLES'
s.render.resolution_x=s.render.resolution_y=res
s.render.resolution_percentage=100
s.cycles.samples=samples
s.cycles.use_denoising=True;s.render.use_persistent_data=True
s.cycles.max_bounces=10;s.cycles.transmission_bounces=8
s.cycles.sample_clamp_indirect=3
s.render.film_transparent=True
s.render.image_settings.file_format='PNG'
s.render.image_settings.color_mode='RGBA'
s.render.image_settings.color_depth='8'
s.view_settings.view_transform='Standard'
s.view_settings.exposure=-.61
try:
 p=b.context.preferences.addons['cycles'].preferences
 p.compute_device_type='OPTIX';p.get_devices()
 for d in p.devices:d.use=(d.type=='OPTIX')
 if any(d.use for d in p.devices):s.cycles.device='GPU'
except Exception as ex: print(ex)
print('Device',s.cycles.device)
def rgb(h):return tuple((int(h[j:j+2],16)/255)**2.2 for j in [0,2,4])+(1,)
def collection(name):
 c=b.data.collections.new(name);s.collection.children.link(c);return c
studio=collection("00    •    Softboxes + orthographic camera")
w=s.world=b.data.worlds.new('Cool white studio')
w.use_nodes=True;w.node_tree.nodes['Background'].inputs[0].default_value=(.32,.41,.56,1)
w.node_tree.nodes['Background'].inputs[1].default_value=.38
cam=b.data.cameras.new('Orthographic  1:1');cam.type='ORTHO';cam.ortho_scale=2.036
camera=b.data.objects.new('Camera',cam);studio.objects.link(camera);s.camera=camera;camera.location=(0,0,6)
rig=b.data.objects.new('Softbox rig',None);studio.objects.link(rig)
def panel(name,pos,wh,power,tint,angle=0):
 l=b.data.lights.new(name,'AREA');l.shape='RECTANGLE';l.energy=power;l.color=rgb(tint)[:3]
 l.size,l.size_y=wh
 ob=b.data.objects.new(name,l);studio.objects.link(ob);ob.parent=rig
 ob.location=pos;ob.rotation_euler=(-Vector(pos)).to_track_quat('-Z','Y').to_euler()
 ob.rotation_euler.rotate_axis("Z",radians(angle))
panel('01  Key',(-2.5,3.9,4.1),(3.9,1.9),245,'f4faff',-15)
panel('02  Arctic edge',(3.8,1.9,1.9),(3,.46),112,'d4edff',14)
panel('03  Blue left',(-3.4,-.7,.25),(2.9,.32),68,'88dfff',-5)
panel('04  Violet veil',(1.8,-3.9,.15),(3.7,.48),91,'d4b3ff',-10)
panel('05  Underlight',(-.9,-2.85,-2.1),(3.5,1.8),166,'a8efff')
panel('06  Crown',(.5,3.4,-1.7),(4.9,1),212,'f9faff')
panel('07  Silver outline',(-.22,2.6,2.7),(5.8,.3),86,'fcfdff',-8)
panel('08  Cushion',(1.2,-3.6,2.3),(5.5,1.22),145,'f7faff',-12)
def mat(name,base,rough=.2,trans=0,metal=.0,coat=.0,emit=.0,ramp=None):
 m=b.data.materials.new(name);m.diffuse_color=rgb(base);m.use_nodes=True
 nodes=m.node_tree.nodes;link=m.node_tree.links.new;bs=nodes['Principled BSDF']
 def inp(sock,val):bs.inputs[sock].default_value=val
 inp('Base Color',rgb(base));inp('Roughness',rough);inp('IOR',1.465)
 inp('Transmission Weight',trans);inp('Coat Weight',coat);inp('Metallic',metal)
 inp('Coat Roughness',.085);inp('Emission Strength',emit);inp('Emission Color',rgb(base))
 if ramp:
  tc=nodes.new('ShaderNodeTexCoord');tc.location=(-850,310)
  sep=nodes.new('ShaderNodeSeparateXYZ');sep.location=(-635,310)
  r=nodes.new('ShaderNodeValToRGB');r.location=(-445,310)
  link(tc.outputs["Generated"],sep.inputs[0]);link(sep.outputs['Y'],r.inputs[0])
  cr=r.color_ramp;cr.interpolation='EASE'
  cr.elements.remove(cr.elements[1])
  for i,(pos,h) in enumerate(ramp):
   x=cr.elements.new(pos) if i else cr.elements[0];x.position=pos;x.color=rgb(h)
  link(r.outputs[0],bs.inputs['Base Color']);link(r.outputs[0],bs.inputs['Emission Color'])
  if 'opaline' in name:
   # A softly curved studio reflection across the upper half.
   def calc(op,a,h,x,y):
    n=nodes.new('ShaderNodeMath');n.operation=op;n.location=(x,y)
    for sock,val in zip(n.inputs,[a,h]):
     if type(val)==float:sock.default_value=val
     else:link(val,sock)
    return n.outputs[0]
   tc.location=(-1930,260);sep.location=(-1730,230)
   wave=calc('MULTIPLY',sep.outputs['X'],5.7,-1520,-90)
   wave=calc('SINE',wave,0.,-1340,-90)
   wave=calc('MULTIPLY',wave,.077,-1160,-90)
   wave=calc('ADD',wave,sep.outputs['Y'],-980,20)
   rr=nodes.new('ShaderNodeValToRGB');rr.location=(-695,-60);cr=rr.color_ramp
   for el,t,l in zip(cr.elements,[.553,.571],[0,.12 if not name.startswith('A') else .046]):
    el.position=t;el.color=(l,l,l,1)
   link(wave,rr.inputs[0])
   mix=nodes.new('ShaderNodeMixRGB');mix.location=(-310,54);mix.inputs[2].default_value=(.77,.9,1,1)
   link(rr.outputs[0],mix.inputs[0]);link(r.outputs[0],mix.inputs[1])
   link(mix.outputs[0],bs.inputs['Base Color']);link(mix.outputs[0],bs.inputs['Emission Color'])
 return m
milk=mat('Enamel  •  soft porcelain','f8fcff',.23,0,.06,.36,.935)
pink=mat('Rose  •  ear glass','ff9fc3',.155,.14,.19,.44,.24,[(0,'af69f7'),(.48,'ff8abc'),(1,'ffe1ed')])
pearl=mat('Pearl  •  ear glass','bbc4ee',.16,.09,.1,.35,.65,[(0,'a5adc8'),(.55,'ded5eb'),(1,'fcf5ff')])
clear=mat('Quartz  •  outer lens','dbf4ff',.058,.985,.01,.43,0)
def obj(name,data,material):
 ob=b.data.objects.new(name,data);col.objects.link(ob);ob.parent=root;data.materials.append(material);return ob
def spline(points,n=14):
 v=[Vector(a) for a in points];q=[]
 for i in range(0,len(v)-1,3):
  a,h,j,e=v[i:i+4]
  for k in range(n):
   t=k/n;u=1-t;q.append(a*u**3+h*3*t*u**2+j*3*u*t**2+e*t**3)
 return q
top=[(0,.59),(.207,.59),(.294,.55),(.37,.604),(.55,.738),(.743,.971),(.832,.931),(.941,.882),(.874,.387),(.886,.221),(.894,.109),(.982,-.057),(.982,-.256),(.982,-.776),(.626,-.949),(0,-.949)]
side=spline(top,22)
outline=side+[Vector(top[-1])]+[Vector((-a.x,a.y)) for a in side[:0:-1]]
earline=spline([(.502,.541),(.542,.603),(.753,.827),(.788,.798),(.83,.766),(.789,.499),(.783,.413),(.781,.366),(.765,.355),(.724,.397),(.669,.458),(.581,.487),(.502,.541)],13)
def volume(name,poly,matl,center,rings):
 verts=[];faces=[];n=len(poly);ox,oy=center
 # Quadratic loft strips with a smooth flattened cap, no high-valence subdivision.
 for step in range(3):
  fine=[rings[0]]
  for (a,b1),(c,d) in zip(rings,rings[1:]):fine.extend([(.75*a+.25*c,.75*b1+.25*d),(.25*a+.75*c,.25*b1+.75*d)])
  rings=fine+[rings[-1]]
 for radius,z in rings:
  prev=len(verts)-n
  for i,(x,y) in enumerate(poly):
   verts.append((ox+radius*(x-ox),oy+radius*(y-oy),z))
   if prev>=0:
    a=prev+i;f=prev+(i+1)%n;faces.append((a,f,f+n,a+n))
 for start,z in [(0,rings[0][1]),(len(verts)-n,rings[-1][1])]:
  k=len(verts);verts.append((ox,oy,z))
  for i in range(n):faces.append((k,start+i,start+(i+1)%n))
 me=b.data.meshes.new(name);me.from_pydata(verts,[],faces);me.update()
 bm=bmesh.new();bm.from_mesh(me);bmesh.ops.recalc_face_normals(bm,faces=list(bm.faces))
 assert all(e.is_manifold for e in bm.edges) and bm.calc_volume(signed=True)>0
 bm.to_mesh(me);bm.free()
 for f in me.polygons:f.use_smooth=True
 ob=obj(name,me,matl)
 return ob
def line(name,pts,r,ma=milk,z=.326):
 data=b.data.curves.new(name,'CURVE');data.dimensions='3D'
 data.bevel_depth=r;data.bevel_resolution=6;data.use_fill_caps=True
 path=data.splines.new('POLY');path.points.add(len(pts)-1)
 for k,(x,y) in enumerate(pts):path.points[k].co=(x,y,z,1)
 obj(name,data,ma)
 for pos,(x,y) in enumerate([pts[0],pts[-1]]):orb(name+str(pos),(x,y,z),r,ma)
def orb(name,pos,r,ma):
 me=b.data.meshes.new(name);bm=bmesh.new()
 bmesh.ops.create_uvsphere(bm,u_segments=40,v_segments=24,radius=r);bm.to_mesh(me);bm.free()
 for f in me.polygons:f.use_smooth=True
 ob=obj(name,me,ma);ob.location=pos;return ob
def bez(name,points,width):
 line(name,spline(points,40)+[points[-1]],width)
palettes=[
 ('A','Relay','d2e0ff',[(0,'bbd5fa'),(.18,'4c5871'),(.4,'586784'),(.75,'8494af'),(1,'bfcee1')]),
 ('B','Wink','84c8ff',[(0,'8bceff'),(.19,'3c5a9f'),(.4,'2860af'),(.76,'669ddd'),(1,'e0f7ff')]),
 ('C','Doze','e5edff',[(0,'f2f6ff'),(.07,'adbfdc'),(.24,'41506b'),(.47,'59697b'),(.79,'d5deea'),(1,'f6faff')])]
cat=outline
for i,(key,name,tint,colors) in enumerate(palettes):
 outline=cat if i else [Vector((.989*sin(k*pi/120),.989*cos(k*pi/120))) for k in range(240)]
 pivot=(0,-.155) if i else (0,0)
 col=collection(key+'    •    '+name)
 root=b.data.objects.new(key+'    •    '+name,None);col.objects.link(root);root.empty_display_size=.12
 root.location.x=i*2.36
 base=mat(key+'  •  opaline core',tint,.22,.04,.31,.24,.73,colors)
 edge=mat(key+'  •  coloured glass',tint,.085,.94,.01,.24,.015)
 volume('01    crystal dome',outline,clear,pivot,[(.3,-.286),(.84,-.26),(.946,-.204),(.99,-.124),(1.006,-.01),(.992,.111),(.948,.21),(.91,.259),(.83,.29),(.7,.31),(.38,.329),(.22,.332)])
 volume('02    tinted rim',outline,edge,pivot,[(.52,-.248),(.928,-.181),(.966,-.091),(.958,.096),(.907,.195),(.8,.228),(.65,.235)])
 volume('03    colour well',outline,base,pivot,[(.54,-.182),(.88,-.16),(.93,-.082),(.918,.043),(.89,.12),(.82,.188),(.77,.207),(.48,.21)])
 for j in ([-1,1] if i else []):
  volume('04    ear inlay',[(j*x,y) for x,y in earline],pearl,(j*.696,.572),[(.67,.12),(.987,.155),(1,.201),(.92,.232),(.68,.252),(.34,.259)])
 if i==0:
  for j,rad in enumerate([.656,.435,.216]):
   arc=[radians(-49+278*k/136) for k in range(137)]
   line('Relay   /  arc %d'%j,[(rad*cos(x),rad*sin(x)-.044) for x in arc],.055)
  white=spline([(0,-.109),(.047,-.109),(.057,-.143),(.086,-.192),(.157,-.313),(.244,-.48),(.288,-.559),(.321,-.621),(.305,-.671),(.236,-.671),(.12,-.671),(-.12,-.671),(-.236,-.671),(-.305,-.671),(-.321,-.621),(-.288,-.559),(-.244,-.48),(-.157,-.313),(-.086,-.192),(-.057,-.143),(-.047,-.109),(0,-.109)],9)
  volume('Relay    /    arrow',[(.87*x,y*.75-.174) for x,y in white],milk,(0,-.465),[(.75,.286),(.993,.31),(1,.353),(.938,.381),(.71,.387)])
 elif i==1:
  line('Wink    /    left',[(-.37,-.205),(-.37,-.045)],.078)
  bez('Wink    /    right',[(.21,-.165),(.285,-.026),(.447,-.026),(.525,-.165)],.056)
 else:
  for j in [-1,1]:
   bez('Doze    /    eye',[(j*.554,-.112),(j*.498,-.255),(j*.29,-.255),(j*.218,-.112)],.056)
 if i:
  nose=spline([(-.144,-.316),(-.159,-.316),(-.151,-.35),(-.126,-.378),(-.09,-.418),(-.027,-.489),(0,-.489),(.027,-.489),(.09,-.418),(.126,-.378),(.151,-.35),(.159,-.316),(.144,-.316),(.064,-.316),(-.064,-.316),(-.144,-.316)],7)
  volume('Porcelain    /    nose',nose,milk,(0,-.38),[(.76,.3),(.98,.32),(1,.351),(.936,.372),(.63,.381)])
 frame=i+1;s.timeline_markers.new(key+'    •    '+name,frame=frame)
 rig.location.x=i*2.36;rig.keyframe_insert(data_path='location',frame=frame)
 camera.location.x=i*2.36;camera.keyframe_insert(data_path='location',frame=frame)
s.frame_start=1;s.frame_end=3;s.frame_set(1)
s.render.filepath='//HuaDrop-##'
for a in b.context.screen.areas:
 if a.type=='VIEW_3D':
  a.spaces.active.region_3d.view_perspective='CAMERA';a.spaces.active.overlay.show_overlays=False
  a.spaces.active.shading.color_type='MATERIAL'
b.ops.wm.save_as_mainfile(filepath=str(out/'HuaDrop.blend'))
for frame,ch in enumerate('ABC',1):
 s.frame_set(frame);s.render.filepath=str(out/(ch+'.png'));b.ops.render.render(write_still=True)
