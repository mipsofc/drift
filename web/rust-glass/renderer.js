import common from './common.wgsl?raw';
import glass from './glass.wgsl?raw';

// Unmodified shaders from MasterKPG/rust-glass @ 92ca11a5902f4804cac4dda4d287b0f44c18914d.
// Copyright (c) 2026 Mohammad Amara. See public/rust-glass-LICENSE.txt.
let pending;
async function createRenderer() {
  const adapter = await navigator.gpu?.requestAdapter();
  if (!adapter) return null;
  const device = await adapter.requestDevice();
  const lifetime = new AbortController();
  device.lost.then(() => {
    pending = undefined;
    lifetime.abort();
  });
  const module = device.createShaderModule({code: common + '\n' + glass});
  const format = navigator.gpu.getPreferredCanvasFormat();
  const blend = {srcFactor:'one', dstFactor:'one-minus-src-alpha'};
  const pipeline = await device.createRenderPipelineAsync({
    layout:'auto', vertex:{module,entryPoint:'vs'},
    fragment:{module,entryPoint:'fs',targets:[{format,blend:{color:blend,alpha:blend}}]},
    primitive:{topology:'triangle-strip'}
  });
  const sampler = device.createSampler({minFilter:'linear',magFilter:'linear',mipmapFilter:'linear'});
  return {device,format,pipeline,sampler,signal:lifetime.signal};
}

export function renderer() {
  return pending ??= createRenderer();
}

// Match the byte layout of Glass and GShape in glass.wgsl. A clear bevel
// surrounds a slightly frosted face so field text stays readable over photos.
function instances(rects, bounds, dpr, fuse, panel) {
  const materials = new Float32Array(52 * rects.length);
  const indices = new Uint32Array(materials.buffer);
  const shapes = new Float32Array(12 * rects.length);
  rects.forEach((rect, i) => {
    const x = (rect.left - bounds.left + rect.width/2)*dpr;
    const y = (rect.top - bounds.top + rect.height/2)*dpr;
    const w = rect.width*dpr/2, h = rect.height*dpr/2;
    const pad = 20*dpr;
    const box = [x-w-pad,y-h-pad,x+w+pad,y+h+pad];
    const offset = i*52;
    materials.set([
      ...box,...box, 0,0,1,0, 0,0,0,0,
      24*dpr,18*dpr,4*dpr,4*dpr, // inner and outer refraction
      .2, (i===0 ? 2.3 : 1.2)*dpr,1,1,
      .065,.65,1.25,0, // face range, saturation, light rotation
      .85,.95*dpr,.22,.18,
      .12,.07,0,.34,
      0,20*dpr,x,y,
      .2,14*dpr,5*dpr,.35
    ],offset);
    indices[offset+12] = i;
    indices[offset+13] = 1;
    const radius = panel ? 17*dpr : h;
    if (panel) {
      // Regular glass face with the same clear bevel as the closed search field.
      materials.set([24*dpr,18*dpr,4*dpr,4*dpr,.16,4.2*dpr,1,1,.06,.52,1.35,0],offset+16);
      materials.set([.9,1.15*dpr,.22,.18,.16,.05,0,.38],offset+28);
    }
    shapes.set([x,y,w,h,radius,radius,2,0,0,0,0,0],i*12);
  });
  // During separation the arrow and drops share one distance field. The
  // shader blends their edges with a smooth minimum, as in SplitButton.
  if (fuse > 0 && rects.length > 2 && rects.length <= 34) {
    const group = materials.subarray(52,104);
    for (let i=2; i<rects.length; i++) {
      const start = i*52;
      for (let j=0; j<4; j++) {
        group[j] = group[j+4] = (j<2 ? Math.min : Math.max)(group[j],materials[start+j]);
      }
    }
    indices[52+13] = rects.length-1;
    group[15] = fuse*dpr;
    return {materials:materials.subarray(0,104),shapes};
  }
  return {materials,shapes};
}

// Upload only the wallpaper under the controls. The shader samples six
// resolutions for its sharp edges, blurred face and surrounding light.
function backdrop(device, image, scene, bounds, width, height, dim, frame) {
  const texture = device.createTexture({
    size:[width,height],format:'rgba8unorm',mipLevelCount:6,
    usage:GPUTextureUsage.TEXTURE_BINDING|GPUTextureUsage.COPY_DST|GPUTextureUsage.RENDER_ATTACHMENT
  });
  const cover = Math.max(scene.width/image.width,scene.height/image.height);
  const left = (scene.width-image.width*cover)/2 + scene.left-bounds.left;
  const top = (scene.height-image.height*cover)/2 + scene.top-bounds.top;
  const canvas = document.createElement('canvas');
  const ctx = canvas.getContext('2d',{alpha:false});
  for (let mipLevel=0; mipLevel<6; mipLevel++) {
    canvas.width = width >> mipLevel;
    canvas.height = height >> mipLevel;
    ctx.scale(canvas.width/bounds.width,canvas.height/bounds.height);
    if (frame) {
      ctx.fillStyle = frame;
      ctx.fillRect(0,0,bounds.width,bounds.height);
      ctx.beginPath();
      ctx.rect(scene.left-bounds.left,scene.top-bounds.top,scene.width,scene.height);
      ctx.clip();
    }
    ctx.drawImage(image,left,top,image.width*cover,image.height*cover);
    if (dim) {
      ctx.fillStyle='rgb(10 14 18 / .28)';
      ctx.fillRect(0,0,bounds.width,bounds.height);
    }
    device.queue.copyExternalImageToTexture({source:canvas},{texture,mipLevel},[canvas.width,canvas.height]);
  }
  return texture;
}

export function drawGlass(gpu, context, canvas, image, scene, rects, dim, cache, fuse, panel=false) {
  const {device,pipeline,sampler} = gpu;
  const bounds = canvas.getBoundingClientRect();
  const dpr = window.devicePixelRatio;
  const width = Math.round(bounds.width*dpr), height = Math.round(bounds.height*dpr);
  if (Math.min(width,height)<32 || Math.max(width,height)>device.limits.maxTextureDimension2D) return false;
  if (canvas.width!==width) canvas.width=width;
  if (canvas.height!==height) canvas.height=height;
  const {materials,shapes} = instances(rects,bounds,dpr,fuse,panel);
  // Shortcut labels animate within a fixed region. Only re-upload if the
  // wallpaper crop changes, even when the controls move every frame.
  const crop = [width,height,scene.width,scene.height,bounds.left-scene.left,bounds.top-scene.top].join(',');
  if (cache.crop!==crop) {
    cache.texture?.destroy();
    const frame = bounds.top<scene.top ? getComputedStyle(canvas).getPropertyValue('--frame') : null;
    cache.texture = backdrop(device,image,scene,bounds,width,height,dim,frame);
    cache.crop = crop;
  }
  const buffers = [];
  function upload(data,usage=GPUBufferUsage.STORAGE) {
    const buffer = device.createBuffer({size:data.byteLength,usage,mappedAtCreation:true});
    new Float32Array(buffer.getMappedRange()).set(data);
    buffer.unmap();
    buffers.push(buffer);
    return {buffer};
  }
  const globals = new Float32Array([width,height,width,height,-.45,-.893,0,dpr,0,0,0,0]);
  const groups = [
    [upload(globals,GPUBufferUsage.UNIFORM),upload(new Float32Array(16)),sampler,upload(materials),upload(shapes)],
    [cache.texture.createView()]
  ];
  const encoder = device.createCommandEncoder();
  const pass = encoder.beginRenderPass({colorAttachments:[{
    view:context.getCurrentTexture().createView(),clearValue:[0,0,0,0],loadOp:'clear',storeOp:'store'
  }]});
  pass.setPipeline(pipeline);
  groups.forEach((resources,index)=>pass.setBindGroup(index,device.createBindGroup({
    layout:pipeline.getBindGroupLayout(index),entries:resources.map((resource,binding)=>({resource,binding}))
  })));
  pass.draw(4,materials.length/52);
  pass.end();
  device.queue.submit([encoder.finish()]);
  buffers.forEach(buffer=>buffer.destroy());
  return true;
}
