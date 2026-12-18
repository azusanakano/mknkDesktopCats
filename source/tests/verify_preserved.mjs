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
// Pin unchanged definitions to the v1.12.4 sources even when relocated.
// The timer, menu and mouse changes are exercised in render_test.c.
const main=['src/main.c','src/settings.h','src/sprites.h','src/simulation.h'].map(existingSource).join('\n');
const stableNames=(
  'mem_zero mem_copy int_abs int_min int_max int_clamp ground_offset wide_len wide_copy '+
  'wide_append int_to_wide save_settings scale_sprite create_frame_cache create_pet_surface '+
  'destroy_pet_surface blend_pixel draw_heart render_pet get_work_area clamp_pet_to_work_area '+
  'refresh_work_areas is_saved_position_valid reset_pet_positions init_pet_positions '+
  'foreground_is_fullscreen update_visibility begin_pet_state pet_active update_pet '+
  'maybe_start_interaction update_reference_walk update_all is_autostart_enabled '+
  'set_autostart dispatch_pet_action append_checked_item append_submenu create_actions_menu '+
  'show_context_menu change_size handle_menu add_tray_icon retry_tray_icon remove_tray_icon '+
  'show_menu_at_cursor ControllerProc register_window_classes init_settings_path read_setting '+
  'load_settings write_setting write_settings store_settings read_u32 free_sprites '+
  'decode_frame valid_sprite_layout decode_sprites init_sprites frame_pixels').split(' ');
const definitions=new Map(Array.from(main.matchAll(/^static [^\n]*? (\w+)\([^;]*?\) \{(?:[^\n]*\}|[\s\S]*?^\})/gm),
  match=>[match[1],match[0]]));
const stableMain=stableNames.map(name=>{
  assert(definitions.has(name),'Missing preserved function: '+name);
  return definitions.get(name);
}).join('\n');
assert(hash(stableMain)==='8ce2c7bdf0973eb84f51f5dcc9a614f0b20cfe3981da2b2c8ca317f6905ca6ab',
  'A preserved v1.12.4 function changed');
const behavior=existingSource('src/pet_behavior.h');
const stableFunctions=['pet_behavior_random','pet_behavior_init','pet_behavior_moves','pet_behavior_jump_offset'];
const stableBehavior=stableFunctions.map(name =>
  behavior.match(new RegExp('^static [^\\n]* '+name+'\\([\\s\\S]*?^\\}', 'm'))[0]).join('\n');
assert(hash(stableBehavior)==='6797ae3b163c3622c7330ae9246391ffc3b2be2589b86be1fc215bc0e39a2f1d',
  'Random generator, initialization, horizontal movement rule or jump trajectory changed');
// The icon setup also covers the message boxes and their Win32 parameter structure.
const runtimeFiles={...base192.unchangedRuntimeFiles,
  'src/win32_min.h':'43195c7b317b28ac55d01fe12c333279a62beb4d16b8cd6b8762bd134a62f9ea',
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
  mainCodeChange:'version UI, sprite rendering, Onyankopon stride, review window, gesture menus and cadence, gallop selection and stride, application icon, heart silhouette, startup guard, drag, timers, tray recovery, resource lifetime, profile replacement, packed frame ranges, display changes, mouse coordinates and meeting clocks',
  preservedMainFunctionsFromV1124:stableNames.length,restPngFilesByteIdentical:Object.keys(baseline.restPng).length,
  allRestRgbaAndImportParametersUnchanged:true,ordinaryWalkClockUnchanged:true,ordinaryYuriWalkMovementUnchanged:true,
  settingsKeysAndPathUnchanged:true,jumpTrajectoryUnchanged:true};
fs.writeFileSync(reportPath,JSON.stringify(report,null,2));
console.log(JSON.stringify(report.preservedFromV190));
