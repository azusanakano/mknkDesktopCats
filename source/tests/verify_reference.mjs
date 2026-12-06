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
  {name:'yuri',sha256:'9d989f4a5198569387e402bdc47518928fd62902f97861d848a4e32da4be4e75',
    sourceWidth:2048,sourceHeight:1024,rowOrigins:[21,504],rowHeights:[512,512]},
  {name:'onyankopon',sha256:'212a0fb69d8d926dbbc690d1a731e8a91266433d86be05c6c5a47cf8644dfb66',
    sourceWidth:2048,sourceHeight:1012,rowOrigins:[21,501],rowHeights:[512,511]}
];
const imports=JSON.parse(fs.readFileSync(path.join(project,'build/assets/reference-import.json'),'utf8'));
const blob=fs.readFileSync(path.join(project,'build/assets/sprites.rle'));
const exe=fs.readFileSync(path.join(project,'dist/mknkDesktopCats.exe'));
assert(exe.indexOf(blob)>=0,'EXE does not contain the complete current asset bundle');
assert(blob.subarray(0,4).toString()==='MKCT','Wrong RLE signature');
assert([2,n,n,2,14,32].every((value,i)=>blob.readUInt32LE(4+i*4)===value),'Wrong RLE geometry or frame counts');
function runtimeFrame(index) {
  let at=blob.readUInt32LE(28+index*8);
  const end=at+blob.readUInt32LE(32+index*8),out=Buffer.alloc(n*n*4);
  assert(at>=28+60*8&&end<=blob.length&&end>at,'Invalid runtime frame range');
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
// Measure the centre of the lowest six opaque rows of each toe. Where the new
// swing paw crosses the planted leg, use the changed pixels to distinguish it.
function toePosition(rgba,left,right,previous) {
  const pixels=[];
  for(let y=302;y<349;y++) for(let x=left;x<right;x++) {
    const p=(y*n+x)*4;
    if(rgba[p+3]<128) continue;
    if(previous && ![0,1,2,3].some(c=>Math.abs(rgba[p+c]-previous[p+c])>=24)) continue;
    pixels.push({x,y});
  }
  assert(pixels.length>0,'Missing hind paw in F07');
  const bottom=pixels.at(-1).y;
  const toe=pixels.filter(pixel=>pixel.y>=bottom-5);
  return {x:Math.round(10*toe.reduce((sum,pixel)=>sum+pixel.x,0)/toe.length)/10,y:bottom};
}
function checkHindPaw(before,after,yuri) {
  const previous=toePosition(before,20,137);
  const revised=toePosition(after,143,196,before);
  const ground=toePosition(before,139,205).y;
  const yuriClearance=toePosition(yuri,130,205).y-toePosition(yuri,20,119).y;
  const advance=Math.round((revised.x-previous.x)*10)/10;
  assert(advance>=65&&advance<=85,'F07 swing paw should reach the arrow beside the planted hind leg');
  assert(Math.abs(ground-revised.y-yuriClearance)<=3,'F07 swing-paw clearance differs from Yuri');
  for(let y=0;y<n;y++) for(let x=0;x<n;x++) {
    const p=(y*n+x)*4;
    if(x<78||x>191||y<211||y>338||(x>=133&&y>=329))
      assert(before.readUInt32LE(p)===after.readUInt32LE(p),'F07 changed outside the hind leg or on the planted toes');
    if(x>=75&&x<115&&y>=303&&y<338) assert(after[p+3]<128,'F07 retained the old dangling foot');
  }
  return {previous,revised,advance,clearance:ground-revised.y,yuriClearance};
}
let preResizePixels=0,transformedPixels=0,visibleTotal=0,greenBackgroundRemoved=0;
let neutralCorePreserved=0,partialAlphaPixels=0,paddingPixels=0;
let discardedBackgroundPixels=0,reusedBackgroundPixels=0;
const cats=[];
let yuriF07,revisedHindPaw;
for(let catIndex=0;catIndex<approved.length;catIndex++) {
  const spec=approved[catIndex],{name,sourceWidth,sourceHeight,rowOrigins,rowHeights}=spec;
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
    let expected=fromSheet;
    if(name==='yuri'&&slot===6) yuriF07=fromSheet;
    if(name==='onyankopon'&&slot===6) {
      const file='walk/onyankopon_f07.png';
      const bytes=fs.readFileSync(path.join(project,'art_source',file));
      const digest='f2431e17d2db5933e6bd555ae153072b4e69aaaa34fa1cae26d8324b043f07a8';
      assert(hash(bytes)===digest,'Unapproved F07 drawing');
      assert(record.artwork?.file===file&&record.artwork.sha256===digest&&
        record.artwork.sheetRgbaSha256===hash(fromSheet),'F07 drawing provenance differs');
      expected=await sharp(bytes).raw().toBuffer();
      revisedHindPaw=checkHindPaw(fromSheet,expected,yuriF07);
    } else assert(!record.artwork,'Unexpected replacement walking frame');
    const {data:png,info:frameInfo}=await sharp(path.join(project,'build/assets/walk',`${name}_walk_${String(slot+1).padStart(2,'0')}.png`)).raw().toBuffer({resolveWithObject:true});
    assert(frameInfo.width===n&&frameInfo.height===n&&frameInfo.channels===4,'Wrong runtime walking PNG geometry');
    assert(record.rgbaSha256===hash(expected),'Approved full-frame RGBA differs');
    assert(png.equals(expected),`Walk frame differs from complete source drawing: ${name} F${slot+1}`);
    for(let y=0;y<n;y++) {
      const sheetAt=((row*n+y)*n*4+col*n)*4;
      assert(png.subarray(y*n*4,(y+1)*n*4).equals(sheet.subarray(sheetAt,sheetAt+n*4)),'PNG / contact sheet frame order mismatch');
    }
    const raw=runtimeFrame(catIndex*14+slot);
    let visible=0,bottom=0,partial=0,opaque=0;
    for(let pixel=0;pixel<n*n;pixel++) {
      const p=pixel*4,a=png[p+3],x=pixel%n,y=Math.floor(pixel/n);
      assert(raw[p]===Math.round(png[p+2]*a/255)&&raw[p+1]===Math.round(png[p+1]*a/255)
        &&raw[p+2]===Math.round(png[p]*a/255)&&raw[p+3]===a,'Walking PNG / embedded runtime RLE differs');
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
    frames.push({frame:slot+1,crop,sourceCellSize:sourceCell,padding,resized:{width:n,height:n},scale,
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
const report={result:'PASS',version,cats,walkingFramesPerCat:8,restFramesPerCat:6,baseFramesPerCat:14,
  runPosesPerCat:16,totalEmbeddedPoses:60,
  walkSource:'2026-09-14 JPEG sheets and the authored Onyankopon F07 whole-frame revision',originalSourceBytesVerified:true,
  sourceCropRgbPreservedBeforeResize:true,exactPreResizeSourceRgbPixels:preResizePixels,preResizeSourceRgbMismatches:0,
  sourceUniformScale:scale,sourceCellSize:sourceCell,runtimeRgbResampled:true,resamplingKernel:'lanczos3',
  transformedRgbaPixelsChecked:transformedPixels,transformedRgbaMismatches:0,
  sourceFrameOrderVerified:true,originalSheetFramesUsed:15,revisedWholeFramesUsed:1,wholeWalkDrawingsVerifiedPerCat:8,
  revisedHindPaw,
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
