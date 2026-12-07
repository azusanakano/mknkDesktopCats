import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import {createRequire} from 'node:module';
const require=createRequire(import.meta.url);
const sharp=process.env.CODEX_PRIMARY_RUNTIME_NODE_MODULES
  ?require(path.join(process.env.CODEX_PRIMARY_RUNTIME_NODE_MODULES,'sharp')):require('sharp');
const project=process.argv[2],n=425,sourceCell=512,ground=349;
const assert=(ok,message)=>{if(!ok)throw new Error(message);};
const hash=data=>crypto.createHash('sha256').update(data).digest('hex');
const same=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
// Independent approved-source constants: never import expectations from the
// production importer. JPEG source bytes remain exact; runtime RGB is resampled.
const columnOrigins=[0,512,1024,1536],scale=n/sourceCell;
const approved=[
  {name:'yuri',drawingSha256:'313aa0977306bcc80f9c6f9256eebb6caf58346497e7b37819d40e975da3de37',sha256:'9d989f4a5198569387e402bdc47518928fd62902f97861d848a4e32da4be4e75',
    sourceWidth:2048,sourceHeight:1024,rowOrigins:[21,504],rowHeights:[512,512]},
  {name:'onyankopon',drawingSha256:'bc553324adbcf1962bdf869adfd8caae4b694f3ba98fd3a6fb92cda841586119',sha256:'212a0fb69d8d926dbbc690d1a731e8a91266433d86be05c6c5a47cf8644dfb66',
    sourceWidth:2048,sourceHeight:1012,rowOrigins:[21,501],rowHeights:[512,511]}
];
const imports=JSON.parse(fs.readFileSync(path.join(project,'build/assets/reference-import.json'),'utf8'));
const blob=fs.readFileSync(path.join(project,'build/assets/sprites.rle'));
const exe=fs.readFileSync(path.join(project,'dist/mknkDesktopCats.exe'));
assert(exe.indexOf(blob)>=0,'EXE does not contain the complete current asset bundle');
assert(blob.subarray(0,4).toString()==='MKCT','Wrong RLE signature');
assert([2,n,n,2,15,32].every((value,i)=>blob.readUInt32LE(4+i*4)===value),'Wrong RLE geometry or frame counts');
function runtimeFrame(index) {
  let at=blob.readUInt32LE(28+index*8);
  const end=at+blob.readUInt32LE(32+index*8),out=Buffer.alloc(n*n*4);
  assert(at>=28+62*8&&end<=blob.length&&end>at,'Invalid runtime frame range');
  let pixel=0;
  while(at<end) {
    const tag=blob[at++],count=tag&127;
    assert(count>0&&pixel+count<=n*n,'Invalid runtime run');
    if(!(tag&128)) {
      assert(at+count*4<=end,'Truncated runtime pixel run');
      blob.copy(out,pixel*4,at,at+count*4);at+=count*4;
    }
    pixel+=count;
  }
  assert(pixel===n*n&&at===end,'Incomplete runtime frame');
  return out;
}
// A walking drawing has one connected silhouette, including all visible paws.
// The caller also checks that the entire outer border is transparent.
function checkWalkSilhouette(rgba,label) {
  const mask=new Uint8Array(n*n);
  let visible=0;
  for(let p=0;p<mask.length;p++) if(rgba[p*4+3]>=128) {mask[p]=1;visible++;}
  const start=mask.indexOf(1);
  assert(start>=0,'Empty walking silhouette: '+label);
  const queue=new Int32Array(visible);
  queue[0]=start;mask[start]=0;
  let reached=1;
  for(let i=0;i<reached;i++) {
    const p=queue[i];
    for(const next of [p-1,p+1,p-n,p+n]) if(mask[next]===1) {
      mask[next]=0;queue[reached++]=next;
    }
  }
  assert(reached===visible,'Detached part in walking silhouette: '+label);
}
// Registration windows identify the two toes even where they partly overlap.
const hindFeet={
  yuri:{stride:48,near:[[139,343],[129,343],[119,343],[109,343],[99,341],[109,326],[134,330],[149,343]],
    far:[[94,336],[96,321],[129,325],[144,338],[134,338],[124,338],[114,338],[104,338]]},
  onyankopon:{stride:112,near:[[169,341],[146,341],[123,341],[100,341],[77,338],[117,315],[172,326],[192,341]],
    far:[[72,333],[112,310],[167,321],[187,336],[164,336],[141,336],[118,336],[95,336]]}
};
function contact(rgba,[cx,cy]) {
  const edge=[];
  for(let x=cx-12;x<=cx+12;x++) for(let y=cy-6;y<=cy+4;y++) {
    const p=(y*n+x)*4+3;
    if(rgba[p]>=128&&rgba[p+n*4]<128&&rgba[p+n*8]<128) edge.push({x,y});
  }
  assert(edge.length,'Missing hind paw near '+[cx,cy]);
  const y=Math.max(...edge.map(p=>p.y));
  const toe=edge.filter(p=>p.y>=y-2);
  return {x:toe.reduce((s,p)=>s+p.x,0)/toe.length,y};
}
function checkStride(feet,first,stride) {
  const step=stride*n/(256*8);
  const cycle=Array.from({length:8},(_,i)=>feet[(first+i)%8]);
  for(let i=1;i<=4;i++) {
    const a=cycle[i-1],b=cycle[i];
    assert(Math.abs(b.x-a.x+step)<5,'Planted hind foot slides relative to desktop');
    assert(Math.abs(b.y-cycle[0].y)<=3,'Supporting hind foot lost ground contact');
  }
  const [lift,reach,land]=[cycle[6],cycle[7],cycle[0]];
  assert(lift.y<=land.y-8&&reach.y<=land.y-6,'Hind paw must lift and clear the ground');
  assert(lift.x<reach.x&&reach.x<land.x,'Swinging hind foot reverses before landing');
}
// Trace the connected lower edge of the torso. Framing the relief against
// the unchanged front of the abdomen makes the check follow the cat's pose.
function bellyDepth(rgba,x) {
  let edge=221;
  while(edge<281&&rgba[(edge*n+x)*4+3]>=128) edge++;
  return edge-1;
}
function checkBelly(rgba,name) {
  const hip=bellyDepth(rgba,184), front=bellyDepth(rgba,216);
  const fullness=hip-front;
  const minimum=name==='yuri'?5:9;
  assert(fullness>=minimum&&fullness<=25,'Lower belly clipped or too deep: '+name);
  // The fill in front of the thigh must continue into the original flank.
  for(let x=176;x<=200;x+=4) assert(bellyDepth(rgba,x)>=front,'Gap in the belly contour: '+name);
  return {edgeNearHip:hip,edgeNearChest:front,fullness};
}
// Follow the outer edge of the hip between the rump and the upper shank.
// Measure the largest inward excursion relative to the two edge anchors.
function checkOuterHip(rgba,name,slot) {
  function leftEdge(y) {
    let x=0;
    while(x<150&&rgba[(y*n+x)*4+3]<128) x++;
    assert(x<150,'Missing outer hip: '+name);
    return x;
  }
  const upper=leftEdge(203), lower=leftEdge(274);
  let inset=0;
  for(let y=215;y<=256;y++) {
    const chord=upper+(lower-upper)*(y-203)/71;
    inset=Math.max(inset,leftEdge(y)-chord);
  }
  // In F02 both reference silhouettes are nearly continuous at the joint.
  assert(inset<=(slot===1?4:10),'Indentation at the back of the hip: '+name+' F'+(slot+1));
  return {upper,lower,maxInset:Math.round(inset*10)/10};
}
let preResizePixels=0,transformedPixels=0,visibleTotal=0,greenBackgroundRemoved=0;
let neutralCorePreserved=0,partialAlphaPixels=0,paddingPixels=0;
let discardedBackgroundPixels=0,reusedBackgroundPixels=0;
const cats=[];
const hindPawTracks={};
for(let catIndex=0;catIndex<approved.length;catIndex++) {
  const spec=approved[catIndex],{name,sourceWidth,sourceHeight,rowOrigins,rowHeights}=spec;
  const drawingFile='walk/'+name+'_cycle.png';
  const art=fs.readFileSync(path.join(project,'art_source',drawingFile));
  assert(hash(art)===spec.drawingSha256,'Approved walking artwork changed: '+name);
  const atlas=sharp(art);
  const geometry=await atlas.metadata();
  assert(geometry.width===4*n&&geometry.height===2*n&&geometry.channels===4,'Bad full-body atlas');
  const feet={near:[],far:[]};
  const input=fs.readFileSync(path.join(project,'art_source/reference',name+'_walk_sheet.jpg'));
  assert(hash(input)===spec.sha256,'Original uploaded JPEG bytes changed: '+name);
  const {data:original,info}=await sharp(input).ensureAlpha().raw().toBuffer({resolveWithObject:true});
  assert(info.width===sourceWidth&&info.height===sourceHeight&&info.channels===4,'Wrong original geometry: '+name);
  const imported=imports[name];
  assert(imported.sha256===spec.sha256&&imported.sourceWidth===sourceWidth&&imported.sourceHeight===sourceHeight,'Import report source mismatch: '+name);
  assert(imported.frames.length===8&&imported.cellSize===n&&imported.displayGroundExclusive===ground,'Import report frame geometry mismatch');
  assert(same(imported.rowOrigins,rowOrigins)&&same(imported.rowHeights,rowHeights),'Unapproved row extraction geometry');
  const {data:sheet,info:sheetInfo}=await sharp(path.join(project,'build/assets',name+'_walk8.png')).raw().toBuffer({resolveWithObject:true});
  assert(sheetInfo.width===n*4&&sheetInfo.height===n*2&&sheetInfo.channels===4,'Wrong transparent contact sheet geometry');
  const files=fs.readdirSync(path.join(project,'build/assets/walk')).filter(x=>x.startsWith(name+'_walk_')&&x.endsWith('.png'));
  assert(files.length===8,'Expected exactly eight walking PNGs per cat');
  const usedSource=new Uint8Array(sourceWidth*sourceHeight),frames=[];
  let maximumBottom=0,catGreenRemoved=0,catNeutralPreserved=0,catDiscarded=0,catReused=0;
  for(let slot=0;slot<8;slot++) {
    const row=Math.floor(slot/4),col=slot%4,left=columnOrigins[col],top=rowOrigins[row];
    const width=sourceCell,height=rowHeights[row],crop={x:left,y:top,width,height};
    const padding={right:0,bottom:sourceCell-height},record=imported.frames[slot];
    assert(record.frame===slot+1&&same(record.crop,crop)&&same(record.padding,padding),'Frame order / crop / source padding changed');
    assert(record.sourceCellSize===sourceCell&&same(record.resized,{width:n,height:n})&&record.scale===scale,'Nonuniform or unapproved image scaling');
    const cropRgb=Buffer.alloc(width*height*3),keyed=Buffer.alloc(sourceCell*sourceCell*4);
    let greenRemoved=0,neutralPreserved=0;
    // Derive the pre-resize source crop and matte independently, including RGB
    // under transparent pixels. The cat receives no per-frame translation.
    for(let y=0;y<height;y++)for(let x=0;x<width;x++) {
      const sourcePixel=(top+y)*sourceWidth+left+x,s=sourcePixel*4;
      const p=(y*sourceCell+x)*4,q=(y*width+x)*3;
      const r=original[s],g=original[s+1],b=original[s+2],sourceAlpha=original[s+3];
      const excess=g-Math.max(r,b);
      const alpha=Math.round(sourceAlpha*Math.max(0,Math.min(1,(40-excess)/32)));
      cropRgb[q]=r;cropRgb[q+1]=g;cropRgb[q+2]=b;
      keyed[p]=r;keyed[p+1]=g;keyed[p+2]=b;keyed[p+3]=alpha;
      // The fixed row rectangles overlap only in empty inter-row background.
      if(usedSource[sourcePixel]) {
        assert(excess>=60&&alpha===0,'Source overlap duplicates visible foreground');catReused++;
      }
      usedSource[sourcePixel]++;
      if(excess>=60){assert(alpha===0,'Obvious green must be transparent');greenRemoved++;}
      if(excess<=0&&sourceAlpha){assert(alpha===sourceAlpha,'Neutral/brown/black fur must remain solid');neutralPreserved++;}
      preResizePixels++;
    }
    paddingPixels+=sourceCell*(sourceCell-height);
    assert(record.cropRgbSha256===hash(cropRgb),'Pre-resize source crop RGB hash mismatch: '+name+' F'+(slot+1));
    assert(record.preResizeRgbaSha256===hash(keyed),'Pre-resize alpha / RGB / padding hash mismatch: '+name+' F'+(slot+1));
    assert(greenRemoved>100000&&neutralPreserved>30000,'Missing source green background or solid fur core');
    const fromSheet=await sharp(keyed,{raw:{width:sourceCell,height:sourceCell,channels:4}})
      .resize(n,n,{kernel:'lanczos3'}).raw().toBuffer();
    const expected=await atlas.clone().extract({left:col*n,top:row*n,width:n,height:n}).raw().toBuffer();
    assert(record.artwork.file===drawingFile&&record.artwork.slot===slot&&
      record.artwork.sha256===spec.drawingSha256&&record.artwork.sheetRgbaSha256===hash(fromSheet),
      'Walking drawing provenance or frame order differs');
    const abdomen=checkBelly(expected,name);
    const hip=checkOuterHip(expected,name,slot);
    for(const side of ['near','far']) feet[side].push(contact(expected,hindFeet[name][side][slot]));
    if(name==='onyankopon'&&slot===6) {
      // In the historical F07 the far leg is immediately behind these toes.
      // Subtract the original sheet to isolate the approved near-paw edit.
      const anchor=await sharp(path.join(project,'art_source/walk/onyankopon_f07.png')).raw().toBuffer();
      const tip=[];
      for(let y=302;y<349;y++) for(let x=143;x<196;x++) {
        const p=(y*n+x)*4;
        if(anchor[p+3]>=128&&[0,1,2,3].some(c=>Math.abs(anchor[p+c]-fromSheet[p+c])>=24))
          tip.push({x,y});
      }
      const bottom=Math.max(...tip.map(p=>p.y));
      const toes=tip.filter(p=>p.y>=bottom-5);
      const center=toes.reduce((sum,p)=>sum+p.x,0)/toes.length;
      const toe=feet.near[slot];
      assert(Math.abs(toe.x-center)<5&&Math.abs(toe.y-bottom)<=2,'Lost the approved F07 reach');
    }
    const {data:png,info:frameInfo}=await sharp(path.join(project,'build/assets/walk',`${name}_walk_${String(slot+1).padStart(2,'0')}.png`)).raw().toBuffer({resolveWithObject:true});
    assert(frameInfo.width===n&&frameInfo.height===n&&frameInfo.channels===4,'Wrong runtime walking PNG geometry');
    assert(record.rgbaSha256===hash(expected),'Approved full-frame RGBA differs');
    assert(png.equals(expected),`Walk frame differs from complete source drawing: ${name} F${slot+1}`);
    for(let y=0;y<n;y++) {
      const sheetAt=((row*n+y)*n*4+col*n)*4;
      assert(png.subarray(y*n*4,(y+1)*n*4).equals(sheet.subarray(sheetAt,sheetAt+n*4)),'PNG / contact sheet frame order mismatch');
    }
    const raw=runtimeFrame(catIndex*15+slot);
    let visible=0,bottom=0,partial=0,opaque=0;
    for(let pixel=0;pixel<n*n;pixel++) {
      const p=pixel*4,a=png[p+3],x=pixel%n,y=Math.floor(pixel/n);
      assert(raw[p]===Math.round(png[p+2]*a/255)&&raw[p+1]===Math.round(png[p+1]*a/255)
        &&raw[p+2]===Math.round(png[p]*a/255)&&raw[p+3]===a,'Walking PNG / embedded runtime RLE differs');
      if(y<185||x>=227) {
        assert(a===fromSheet[p+3],'Head, torso or foreleg silhouette changed');
        if(a===255) assert(png.readUInt32LE(p)===fromSheet.readUInt32LE(p),'Fur outside the hindquarters changed');
      }
      if(a){visible++;bottom=Math.max(bottom,y+1);if(a===255)opaque++;else partial++;}
      if(x===0||y===0||x===n-1||y===n-1)assert(a===0,'Foreground reaches runtime image boundary');
      transformedPixels++;
    }
    assert(visible>20000&&visible<80000&&opaque>20000,'Unexpected runtime visible/solid fur coverage');
    checkWalkSilhouette(png,`${name} F${slot+1}`);
    assert(bottom<=ground,'Runtime foreground exceeds preserved placement reference');
    assert(record.visiblePixels===visible&&record.groundExclusive===bottom,'Import report measured visibility mismatch');
    visibleTotal+=visible;maximumBottom=Math.max(maximumBottom,bottom);partialAlphaPixels+=partial;
    catGreenRemoved+=greenRemoved;catNeutralPreserved+=neutralPreserved;
    frames.push({frame:slot+1,crop,abdomen,hip,sourceCellSize:sourceCell,padding,resized:{width:n,height:n},scale,
      cropRgbSha256:hash(cropRgb),preResizeRgbaSha256:hash(keyed),rgbaSha256:hash(png),
      visiblePixels:visible,opaquePixels:opaque,groundExclusive:bottom,partialAlphaPixels:partial,
      sourceGreenBackgroundPixelsRemoved:greenRemoved,sourceNeutralCorePixelsPreserved:neutralPreserved});
  }
  for(let pixel=0;pixel<usedSource.length;pixel++)if(!usedSource[pixel]) {
    const s=pixel*4;
    assert(original[s+1]-Math.max(original[s],original[s+2])>=60,'Crop discarded non-background source pixels');catDiscarded++;
  }
  assert(maximumBottom<=ground&&maximumBottom>=ground-3,'Unexpected maximum foreground bottom');
  assert(new Set(frames.map(f=>f.cropRgbSha256)).size===8,'Duplicate source frame');
  assert(new Set(frames.map(f=>f.rgbaSha256)).size===8,'Duplicate transformed frame');
  checkStride(feet.near,7,hindFeet[name].stride);
  checkStride(feet.far,3,hindFeet[name].stride);
  hindPawTracks[name]=feet;
  greenBackgroundRemoved+=catGreenRemoved;neutralCorePreserved+=catNeutralPreserved;
  discardedBackgroundPixels+=catDiscarded;reusedBackgroundPixels+=catReused;
  cats.push({name,sourceSha256:spec.sha256,sourceWidth,sourceHeight,rowOrigins,rowHeights,
    displayGroundExclusive:ground,maximumVisibleBottom:maximumBottom,discardedBackgroundPixels:catDiscarded,
    reusedBackgroundPixels:catReused,frames});
}
const version=fs.readFileSync(path.join(project,'VERSION'),'utf8').trim();
assert(version===JSON.parse(fs.readFileSync(path.join(project,'package.json'),'utf8')).version,'Version metadata disagree');
for(const text of ['mknkDesktopCats','\\mknkDesktopCats','\\settings.ini','v'+version])
  assert(exe.includes(Buffer.from(text,'utf16le')),'Missing app identity/version: '+text);
assert(partialAlphaPixels>0,'Expected smooth matte/resampled alpha edges');
const report={result:'PASS',version,cats,walkingFramesPerCat:8,restFramesPerCat:6,typingFramesPerCat:1,baseFramesPerCat:15,
  runPosesPerCat:16,totalEmbeddedPoses:62,
  walkSource:'Original JPEGs and two registered eight-pose full-body walking sheets',originalSourceBytesVerified:true,
  sourceCropRgbPreservedBeforeResize:true,exactPreResizeSourceRgbPixels:preResizePixels,preResizeSourceRgbMismatches:0,
  sourceUniformScale:scale,sourceCellSize:sourceCell,runtimeRgbResampled:true,resamplingKernel:'lanczos3',
  transformedRgbaPixelsChecked:transformedPixels,transformedRgbaMismatches:0,
  sourceFrameOrderVerified:true,originalSheetFramesUsed:0,revisedWholeFramesUsed:16,wholeWalkDrawingsVerifiedPerCat:8,
  hindPawTracks,
  connectedWalkSilhouettesVerified:true,
  visiblePixels:visibleTotal,greenBackgroundPixelsRemoved:greenBackgroundRemoved,neutralCorePixelsPreserved:neutralCorePreserved,
  partialAlphaPixels,paddingPixels,discardedBackgroundPixels,reusedBackgroundPixels,
  sourceCropCoordinateMismatches:0,sourcePoseWarp:false,sourceFrameReordering:false,sourcePerFrameAlignment:false,
  rowLayoutNormalization:true,cellSize:n,alphaEstimated:true,alphaGroundTruthAvailable:false,
  embeddedAssetBytesVerified:blob.length,runtimeWalkPremultipliedPixelsChecked:transformedPixels,
  exeBytes:exe.length,exeSha256:hash(exe),normalCycleMs:1200,cycleMs:{slow:2400,normal:1200,fast:800},
  windowsDesktopLaunchTested:false,windowsCpuMeasured:false};
fs.writeFileSync(path.join(project,'build/reference-validation.json'),JSON.stringify(report,null,2));
console.log(JSON.stringify({result:'PASS',cats:2,framesPerCat:8,originalSourceBytesVerified:true,
  exactPreResizeSourceRgbPixels:preResizePixels,transformedRgbaPixelsChecked:transformedPixels,
  transformedRgbaMismatches:0,runtimeRgbResampled:true,resamplingKernel:'lanczos3',
  discardedBackgroundPixels,reusedBackgroundPixels,alphaEstimated:true,embeddedAssetBytesVerified:blob.length}));
