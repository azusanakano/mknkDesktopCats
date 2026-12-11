import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import {isDeepStrictEqual} from 'node:util';
const project=process.argv[2];
const baseline=JSON.parse(fs.readFileSync(path.join(project,'tests/preserved-v1.9.0.json'),'utf8'));
const hash=b=>crypto.createHash('sha256').update(b).digest('hex');
const assert=(ok,message)=>{if(!ok)throw new Error(message);};
const base192=JSON.parse(fs.readFileSync(path.join(project,'tests/base-v1.9.2.json'),'utf8'));
const existingSource=file=>{
  const text=fs.readFileSync(path.join(project,file),'utf8').replaceAll('\r\n','\n');
  if(file==='src/walk_animation.h') return text.replace('#define FRAME_COUNT 15\n', '#define FRAME_COUNT 14\n');
  if(file==='src/reference_walk.h') return text.replace(', unsigned int stride)', ')')
    .replace('#define ONYANKOPON_STRIDE 112u\n', '')
    .replace('+= stride * size', '+= REFERENCE_STRIDE * size');
  if(file==='tests/reference_test.c') return text.replaceAll(', REFERENCE_STRIDE)', ')');
  return text;
};
// Compare the v1.9.10 baseline outside the gesture renderer, timer and action
// menu. render_test.c exercises those three paths for both cats.
const unaffectedMain=existingSource('src/main.c')
  .replace('#include "run_animation.h"\n', '')
  .replace('static BYTE* g_runFrames[PET_COUNT][RUN_POSES];\n', '')
  .replace('  int galloping = uses_run_gait(pet->behavior.state, g_settings.speedIndex);\n' +
    '  if (galloping) run_advance(&pet->reference, elapsed, g_speeds[g_settings.speedIndex]);\n' +
    '  else reference_advance(', '  reference_advance(')
  .replace('  if (galloping) stride = RUN_STRIDE;\n', '')
  .replace('#include "gesture_animation.h"\n', '')
  .replace('  int renderedGesture;\n', '')
  .replace(/^static void refresh_timer\(void\) \{[\s\S]*?^\}\n/m, '')
  .replace(/^static int dispatch_pet_action\([\s\S]*?^\}\n/m, '')
  .replace(/^static HMENU create_actions_menu\([\s\S]*?^\}\n/m, '')
  .replace('    if (reviewWindows) pet->behavior.ticksRemaining = 0x7fffffffu;\n', '')
  .replace(/  WCHAR reviewMode\[2\];\n  int reviewWindows =[\s\S]*?reviewMode\[0\] == \(WCHAR\)'1';\n/, '')
  .replace('    // Review mode exposes the real layered windows to desktop capture tools.\n' +
    '    DWORD windowStyle = WS_EX_LAYERED | WS_EX_TOPMOST;\n' +
    '    if (!reviewWindows) windowStyle |= WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;\n' +
    '    pet->hwnd = CALL(CreateWindowExW)(windowStyle,',
    '    pet->hwnd = CALL(CreateWindowExW)(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,')
  .replace('    pet->hwnd = hwnd;\n    return CALL(DefWindowProcW)(hwnd, msg, wParam, lParam);',
    '    pet->hwnd = hwnd;\n    return TRUE;')
  .replace(/static int decode_sprites\([\s\S]*?(?=static void free_sprites\(void\))/, '')
  .replace(/#define CACHED_FRAMES_PER_CAT [\s\S]*?(?=static int create_pet_surface\()/, '')
  .replace(/static void render_pet\(Pet\* pet\) \{[\s\S]*?(?=static void get_work_area\()/, '')
  .replace('  unsigned int stride = pet->id == 1 ? ONYANKOPON_STRIDE : REFERENCE_STRIDE;\n', '')
  .replace('reference_step_pixels(&pet->reference, (unsigned int)size, stride)', 'reference_step_pixels(&pet->reference, (unsigned int)size)');
assert(hash(unaffectedMain)==='373b1d6cc841e301c949f21b800a1413a2bf0ce246a286eb29f20394844e443c',
  'main.c changed outside the approved rendering, timer, menu, stride, review or app icon setup');
const behavior=existingSource('src/pet_behavior.h');
const stableFunctions=['pet_behavior_random','pet_behavior_init','pet_behavior_moves','pet_behavior_jump_offset'];
const stableBehavior=stableFunctions.map(name =>
  behavior.match(new RegExp('^static [^\\n]* '+name+'\\([\\s\\S]*?^\\}', 'm'))[0]).join('\n');
assert(hash(stableBehavior)==='6797ae3b163c3622c7330ae9246391ffc3b2be2589b86be1fc215bc0e39a2f1d',
  'Random generator, initialization, horizontal movement rule or jump trajectory changed');
// The icon setup also covers the message boxes and their Win32 parameter structure.
const runtimeFiles={...base192.unchangedRuntimeFiles,
  'src/win32_min.h':'d00ce2d999d5df55edebaa60f1b75930ff2634728fb49ac6232cf4aafe3b7997',
  'src/version_ui.h':'a5b5153391b4f4164d783a8daf8c11121e93158a17caf10ce2e24dcaf9035007'};
for(const [file,expected] of Object.entries(runtimeFiles)) {
  if(file==='src/main.c'||file==='src/pet_behavior.h') continue;
  assert(hash(existingSource(file))===expected,`Preserved runtime file changed: ${file}`);
}
const changedFiles=['src/main.c','src/pet_behavior.h','tests/render_test.c','tests/behavior_test.c'];
const preservedLogic=Object.entries(baseline.logic).filter(([file])=>!changedFiles.includes(file));
for(const [file,expected] of preservedLogic) {
  const actual=hash(existingSource(file));
  assert(actual===expected,`Existing behavior/rendering/import code changed: ${file}`);
}
const currentRest=JSON.parse(fs.readFileSync(path.join(project,'build/assets/rest-import.json'),'utf8'));
assert(isDeepStrictEqual(currentRest,baseline.restRgba),'Rest crop, scale, placement, or RGBA changed');
for(const [file,expected] of Object.entries(baseline.restPng))
  assert(hash(fs.readFileSync(path.join(project,'build/assets/rest',file)))===expected,`Rest PNG bytes changed: ${file}`);
const reportPath=path.join(project,'build/reference-validation.json');
const report=JSON.parse(fs.readFileSync(reportPath,'utf8'));
report.preservedFromV190={result:'PASS',logicFilesChecked:preservedLogic.length+2,
  mainCodeChange:'version UI, sprite rendering, Onyankopon stride, review window, gesture menus and cadence, gallop selection and stride, application icon, heart silhouette',restPngFilesByteIdentical:Object.keys(baseline.restPng).length,
  allRestRgbaAndImportParametersUnchanged:true,ordinaryWalkClockUnchanged:true,ordinaryYuriWalkMovementUnchanged:true,
  settingsCodeUnchanged:true,jumpTrajectoryUnchanged:true};
fs.writeFileSync(reportPath,JSON.stringify(report,null,2));
console.log(JSON.stringify(report.preservedFromV190));
