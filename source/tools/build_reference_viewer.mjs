import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import {SOURCES} from './import_reference.mjs';
import {buildGesturePreviews} from './build_gesture_preview.mjs';
const [,,project,output]=process.argv;
if(!project||!output) throw new Error('usage: build_reference_viewer.mjs <source-dir> <output.html>');
const artwork=path.join(project,'build/assets');
const reports=JSON.parse(fs.readFileSync(path.join(artwork,'reference-import.json'),'utf8'));
const asset=JSON.parse(fs.readFileSync(path.join(artwork,'asset-report.json'),'utf8'));
const restReports=JSON.parse(fs.readFileSync(path.join(artwork,'rest-import.json'),'utf8'));
const restActions=['sit','sleep','stretch','paw','jump','alert'];
const walkingFrames=asset.walkingFramesPerCat;
if(walkingFrames!==8 || asset.framesPerCat!==walkingFrames+restActions.length)
  throw new Error('Expected eight walking frames and six restored poses');
if(asset.runPosesPerCat!==16 || asset.runCycleColumns!==4)
  throw new Error('Expected two 4 by 4 running cycles');
const gestures=await buildGesturePreviews(project);
const data=Object.entries(SOURCES).map(([name,source],index)=>{
  const report=reports[name];
  const original=fs.readFileSync(path.join(project,'art_source/reference',source.file));
  if(crypto.createHash('sha256').update(original).digest('hex')!==source.sha256) throw new Error(`Unapproved source: ${name}`);
  if(report.sha256!==source.sha256 || report.cellSize!==asset.width ||
     report.frames.length!==walkingFrames) throw new Error(`Stale import report: ${name}`);
  const restReport=restReports[name];
  if(!restReport || restReport.cellSize!==asset.width)
    throw new Error(`Missing or stale restored-pose report: ${name}`);
  const rest=Object.fromEntries(restActions.map(action=>[action,
    'data:image/png;base64,'+fs.readFileSync(path.join(artwork,'rest',`${name}_${action}.png`)).toString('base64')]));
  const cycle=name==='onyankopon'?{
    image:'data:image/png;base64,'+fs.readFileSync(path.join(artwork,'onyankopon_walk_cycle.png')).toString('base64'),
    columns:asset.onyankoponCycleColumns,
    posesPerFrame:asset.onyankoponWalkingPoses/walkingFrames,
  }:null;
  return {name,groundExclusive:report.displayGroundExclusive,
    restGroundExclusive:restReport.displayGroundExclusive,rest,gestures:gestures[index],
    sourceWidth:report.sourceWidth,sourceHeight:report.sourceHeight,sourceCellSize:report.sourceCellSize,
    columns:report.columns,rows:report.rows,crops:report.frames.map(frame=>frame.crop),cycle,
    run:'data:image/png;base64,'+fs.readFileSync(path.join(artwork,name+'_run_cycle.png')).toString('base64'),
    original:'data:image/jpeg;base64,'+original.toString('base64'),
    sheet:'data:image/png;base64,'+fs.readFileSync(path.join(artwork,name+'_walk8.png')).toString('base64')};
});
const template=fs.readFileSync(path.join(project,'tools/walk_viewer_template.html'),'utf8');
const behavior=fs.readFileSync(path.join(project,'src/pet_behavior.h'),'utf8');
const jumpTicks=Number(behavior.match(/^#define JUMP_TICKS (\d+)u$/m)[1]);
fs.mkdirSync(path.dirname(output),{recursive:true});
fs.writeFileSync(output,template.replace('__IMAGE_DATA__',JSON.stringify(data))
  .replace('__APP_ICON__',fs.readFileSync(path.join(project,'art_source/icon/mknkDesktopCats.ico')).toString('base64'))
  .replaceAll('__APP_VERSION__',asset.version)
  .replace('__VIEWER_CONFIG__',JSON.stringify({cellSize:asset.width,frames:walkingFrames,
    restActions,cycleMs:asset.cycleMs,jumpTicks,runFrames:asset.runPosesPerCat,runColumns:asset.runCycleColumns,
    commonGround:Math.max(...data.flatMap(p=>[p.groundExclusive,p.restGroundExclusive]))})));
console.log('Two-cat offline viewer written with walking, running and rest animations');
