import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import {fileURLToPath} from 'node:url';
import {createRequire} from 'node:module';
import {throws} from 'node:assert/strict';
import {spriteReader, withRenderer} from '../tools/build_gesture_preview.mjs';
const require=createRequire(import.meta.url);
const sharp=process.env.CODEX_PRIMARY_RUNTIME_NODE_MODULES
  ?require(path.join(process.env.CODEX_PRIMARY_RUNTIME_NODE_MODULES,'sharp')):require('sharp');
const assert=(v,m)=>{if(!v)throw new Error(m);};
const assets=path.dirname(process.argv[2]);
const blob=fs.readFileSync(process.argv[2]),n=425,framesPerCat=15,hashes=new Set();
const firstRun=2*framesPerCat,runPoses=16,runColumns=4,count=firstRun+2*runPoses;
// Independent digests of the original sheets and their sixteen complete
// drawings, cropped, uniformly scaled and converted to the EXE's BGRA order.
const runArt = [
  {cat:'yuri', source:'13dc9cf3bbbd6fcf011489ba57f629ad52a70fad505021d36254b982b674d347',
    frames:'0337db226ea676bc192f122756d75409c89b036d428883043d6229b1986318bf'},
  {cat:'onyankopon', source:'50274abcf235ad99a72837a9fd71c31f24e2cb20206f2953af2c69847440fdbe',
    frames:'81dac2ada1c4ae8305bf43eff0c6181e6e60fb72a431ced8cfb6b6799dd4015c'},
];
const runSheets=runArt.map(({cat,source})=>{
  const original=fs.readFileSync(new URL('../art_source/run/'+cat+'_run_sheet.png',import.meta.url));
  assert(crypto.createHash('sha256').update(original).digest('hex')===source,cat+' run artwork changed');
  return sharp(path.join(assets,cat+'_run_cycle.png'));
});
const runDigests=runArt.map(()=>crypto.createHash('sha256'));
for (const sheet of runSheets) {
  const info=await sheet.metadata();
  assert(info.width===n*runColumns&&info.height===n*runPoses/runColumns&&info.channels===4,'bad run atlas geometry');
}
const restNames=['sit','sleep','stretch','paw','jump','alert'];
assert(blob.subarray(0,4).toString()==='MKCT','bad magic');
assert([2,n,n,2,framesPerCat,2*runPoses].every((v,i)=>blob.readUInt32LE(4+i*4)===v),'bad asset header');
const project = fileURLToPath(new URL('../', import.meta.url));
const readPreview = await withRenderer(project, helper => {
  const read = data => spriteReader(helper, data);
  const valid = read(blob);
  throws(() => valid(count), RangeError);
  throws(() => read(blob.subarray(0, 27)), /header/);
  throws(() => read(blob.subarray(0, -1)), /range/);
  // Insert one zero-length run in a valid sit pose. Keep all later ranges valid.
  const end = blob.readUInt32LE(28 + 9 * 8);
  const bad = Buffer.concat([blob.subarray(0, end), Buffer.from([0]), blob.subarray(end)]);
  bad.writeUInt32LE(blob.readUInt32LE(32 + 8 * 8) + 1, 32 + 8 * 8);
  for (let i = 9; i < count; i++)
    bad.writeUInt32LE(blob.readUInt32LE(28 + i * 8) + 1, 28 + i * 8);
  throws(() => read(bad), /Invalid sprite run/);
  bad.writeUInt32LE(blob.readUInt32LE(28), 36);
  throws(() => read(bad), /range/);
  return valid;
});
// All twelve historical resting poses retain their exact encoded bytes.
const preserved=crypto.createHash('sha256');
for (const [start,end] of [[8,14],[23,29]])
  preserved.update(blob.subarray(blob.readUInt32LE(28+start*8),blob.readUInt32LE(28+end*8)));
assert(preserved.digest('hex')==='71102789a9154c0245a66dfc9b3c98c610c79e2f3f4a72acc32da1314d960443','A restored resting pose changed');
// Measure the displayed silhouettes after decoding the same pixels as the EXE.
// Alpha >= 128 ignores faint fur around the paws. The lower third contains
// the legs in both portraits, so its width distinguishes gathering from reach.
function runBounds(raw) {
  let bottom=0, left=n, right=-1;
  for(let y=275;y<n;y++) for(let x=0;x<n;x++) {
    if(raw[(y*n+x)*4+3]<128) continue;
    bottom=y; left=Math.min(left,x); right=Math.max(right,x);
  }
  return {bottom, footSpan:right-left};
}
const gallops=[[],[]];
let next=28+count*8,checked=0,minCoverage=1,maxCoverage=0;
for(let index=0;index<count;index++){
  const start=blob.readUInt32LE(28+index*8),end=start+blob.readUInt32LE(32+index*8);
  assert(start===next&&end>start&&end<=blob.length,'bad frame range');next=end;
  const slot=index%framesPerCat;
  let image;
  if (index>=firstRun) {
    const run=index-firstRun, slot=run%runPoses;
    image=runSheets[Math.floor(run/runPoses)].clone().extract({
      left:slot%runColumns*n,top:Math.floor(slot/runColumns)*n,width:n,height:n
    });
  } else {
    const cat=index<framesPerCat?'yuri':'onyankopon';
    if(slot===14) {
      const portrait=fs.readFileSync(new URL('../art_source/typing/'+cat+'.png',import.meta.url));
      const expected=cat==='yuri'?'c4624f9e3f29e3ec72c4039ec19f6d4b17431618a2003fec93da8f0fb3ba3df7':'ad05ed78b5d736d6a9933bd235a0966b58c2fb5918514b5f0bdc1a07ddc7985c';
      assert(crypto.createHash('sha256').update(portrait).digest('hex')===expected,'Typing artwork changed: '+cat);
      image=sharp(portrait);
    } else {
      const pngPath=slot<8?path.join('walk',`${cat}_walk_${String(slot+1).padStart(2,'0')}.png`)
        :path.join('rest',`${cat}_${restNames[slot-8]}.png`);
      image=sharp(path.join(assets,pngPath));
    }
  }
  const {data:rgba,info}=await image.raw().toBuffer({resolveWithObject:true});
  assert(info.width===n&&info.height===n&&info.channels===4,'bad PNG format');
  assert(rgba.length===n*n*4,'bad PNG dimensions');
  const raw=Buffer.alloc(n*n*4);let at=start,pixel=0,visible=0;
  while(at<end){const tag=blob[at++],run=tag&127;assert(run&&pixel+run<=n*n,'bad run');
    if(!(tag&128)){assert(at+run*4<=end,'truncated run');blob.copy(raw,pixel*4,at,at+run*4);at+=run*4;}pixel+=run;}
  assert(pixel===n*n&&at===end,'incomplete frame');
  assert(raw.equals(readPreview(index)), 'Rust / independently decoded frame mismatch');
  if(index>=firstRun) {
    const runCat=Math.floor((index-firstRun)/runPoses);
    gallops[runCat].push(runBounds(raw));
    runDigests[runCat].update(raw);
  }
  for(let p=0;p<n*n;p++){const q=p*4,a=rgba[q+3];
    assert(raw[q]===Math.round(rgba[q+2]*a/255)&&raw[q+1]===Math.round(rgba[q+1]*a/255)&&raw[q+2]===Math.round(rgba[q]*a/255)&&raw[q+3]===a,'PNG / RLE mismatch');
    if(a)visible++;checked++;
    if(p<n||p>=n*(n-1)||p%n===0||p%n===n-1)assert(a===0,'clipped foreground');
  }
  const c=visible/(n*n);assert(c>(index>=firstRun||slot<8?0.15:0.03)&&c<0.60,'bad mask coverage');
  minCoverage=Math.min(minCoverage,c);maxCoverage=Math.max(maxCoverage,c);
  hashes.add(crypto.createHash('sha256').update(raw).digest('hex'));
}
assert(next===blob.length&&hashes.size===count,'trailing data / repeated frames');
for(const [i,art] of runArt.entries())
  assert(runDigests[i].digest('hex')===art.frames,art.cat+' runtime frames differ from the full-body drawings');
for(const poses of gallops) {
  for(const half of [poses.slice(0,8),poses.slice(8)]) {
    const bottoms=half.map(p=>p.bottom);
    const planted=Math.max(...bottoms);
    assert(Math.abs(planted-348)<=6 && Math.min(...bottoms)<=planted-8,
      'each half of a gallop needs both planted feet and visible flight');
  }
  const spans=poses.map(p=>p.footSpan);
  assert(Math.max(...spans)-Math.min(...spans)>=75,'running legs do not gather and extend');
}
console.log(JSON.stringify({result:'PASS',width:n,height:n,cats:2,baseFramesPerCat:framesPerCat,walkDrawingsPerCat:8,runPosesPerCat:runPoses,restFramesPerCat:6,uniqueFrames:hashes.size,encodedBytes:blob.length,premultipliedPixelsChecked:checked,minCoverage,maxCoverage},null,2));
