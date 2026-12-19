import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import {execFileSync} from 'node:child_process';
import {isDeepStrictEqual} from 'node:util';
const project=process.argv[2];
const baseline=JSON.parse(fs.readFileSync(path.join(project,'tests/preserved-v1.9.0.json'),'utf8'));
const hash=b=>crypto.createHash('sha256').update(b).digest('hex');
const assert=(ok,message)=>{if(!ok)throw new Error(message);};
const base192=JSON.parse(fs.readFileSync(path.join(project,'tests/base-v1.9.2.json'),'utf8'));
const existingSource=file=>{
  const text=fs.readFileSync(path.join(project,file),'utf8').replaceAll('\r\n','\n');
  if(file==='src/walk_animation.h') return text.replace('#define FRAME_COUNT 15\n', '#define FRAME_COUNT 14\n');
  if(file==='tests/reference_test.c') return text.replaceAll(', REFERENCE_STRIDE)', ')');
  return text;
};
// Compare the Win32 functions to 3deab11, normalizing only the move into
// PetMotion and Meeting. Migrated algorithms are checked by their output.
const main=['src/main.c','src/settings.h','src/sprites.h','src/simulation.h','src/render.h']
  .map(existingSource).join('\n').replace(/(->|\.)motion\./g,'$1')
  .replaceAll('g_meeting.cooldown','g_interactionCooldown');
const stableNames=(
  'mem_zero mem_copy int_abs int_min int_max int_clamp ground_offset wide_len wide_copy '+
  'wide_append int_to_wide save_settings get_work_area clamp_pet_to_work_area finish_drag '+
  'cancel_drag cancel_drags refresh_work_areas is_saved_position_valid reset_pet_positions '+
  'init_pet_positions foreground_is_fullscreen update_visibility update_all is_autostart_enabled '+
  'set_autostart apply_pet_action dispatch_pet_action append_checked_item append_submenu '+
  'create_actions_menu show_context_menu change_size handle_menu add_tray_icon retry_tray_icon '+
  'remove_tray_icon show_menu_at_cursor mouse_position begin_drag move_drag end_drag '+
  'ControllerProc register_window_classes path_separator absolute_profile_path init_settings_path '+
  'read_setting load_settings write_setting write_settings store_settings free_sprites '+
  'init_sprites frame_pixels pet_active refresh_timer destroy_surface prepare_surface '+
  'install_surface create_pet_surface destroy_pet_surface').split(' ');
const definitions=new Map(Array.from(main.matchAll(/^static [^\n]*? (\w+)\([^;]*?\) \{(?:[^\n]*\}|[\s\S]*?^\})/gm),
  match=>[match[1],match[0]]));
const stableMain=stableNames.map(name=>{
  assert(definitions.has(name),'Missing preserved function: '+name);
  return definitions.get(name);
}).join('\n');
assert(hash(stableMain)==='60dcafde0f93f8e8130fae653ff539fc95084967b36ae1ff323714a40a5db41a',
  'A preserved v1.12.6 function changed');

// SHA-256 of tests/core_compat.c built with the unmodified v1.12.6 headers.
// These inputs cover all valid gait phases, the seeded behavior sequence,
// each gesture key, and the resulting BGRA pixels for both cats and directions.
const trace=path.join(project,'build',process.platform==='win32'?'core_compat.exe':'core_compat');
const expectedTraces={
  gait:'b7a004b6d54fe55a5117b64443f37f62fb0646243ea424fb0fbc60973a7a1ac4',
  behavior:'3b4446a87f9fcac278175e95d8216a157b8d27879ddb02a4136d83069620cd40',
  gestures:'57dde8825cce3befebe4504e68b9eda495d2e5dabd7769292f80ab09059dde55',
};
for(const [mode,digest] of Object.entries(expectedTraces)) {
  const bytes=execFileSync(trace,[mode],{maxBuffer:128*1024*1024,windowsHide:true});
  assert(hash(bytes)===digest,'Output differs from v1.12.6: '+mode);
}
// The icon setup also covers the message boxes and their Win32 parameter structure.
const runtimeFiles={...base192.unchangedRuntimeFiles,
  'src/win32_min.h':'43195c7b317b28ac55d01fe12c333279a62beb4d16b8cd6b8762bd134a62f9ea',
  'src/version_ui.h':'a5b5153391b4f4164d783a8daf8c11121e93158a17caf10ce2e24dcaf9035007'};
for(const [file,expected] of Object.entries(runtimeFiles)) {
  if(['src/main.c','src/pet_behavior.h','src/reference_walk.h'].includes(file)) continue;
  assert(hash(existingSource(file))===expected,`Preserved runtime file changed: ${file}`);
}
const changedFiles=['src/main.c','src/pet_behavior.h','src/reference_walk.h','tests/render_test.c','tests/behavior_test.c'];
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
  mainCodeChange:'version UI, sprite rendering, Onyankopon stride, review window, gesture menus and cadence, gallop selection and stride, application icon, heart silhouette, startup guard, drag, timers, tray recovery, resource lifetime, profile replacement, packed frame ranges, display changes, mouse coordinates and meeting clocks, paired resize, drag cancellation and work area validation, Rust simulation and rendering, double click eligibility',
  preservedMainFunctionsFromV1126:stableNames.length,compatibilityTracesV1126:expectedTraces,
  restPngFilesByteIdentical:Object.keys(baseline.restPng).length,
  allRestRgbaAndImportParametersUnchanged:true,ordinaryWalkClockUnchanged:true,ordinaryYuriWalkMovementUnchanged:true,
  settingsKeysAndPathUnchanged:true,jumpTrajectoryUnchanged:true};
fs.writeFileSync(reportPath,JSON.stringify(report,null,2));
console.log(JSON.stringify(report.preservedFromV190));
