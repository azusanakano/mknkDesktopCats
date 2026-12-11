/* Exercise the real renderer with small Windows API stubs on the build host.
   This validates pixel/cache behavior; it is not a Windows desktop smoke test. */
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "../src/main.c"

static int uploads, moves;
static int allocations;
static unsigned int requestedTimer;
static int timerChanges;
static UINT_PTR MSABI set_timer(HWND hwnd, UINT_PTR id, UINT ms, void* callback) {
  (void)hwnd; (void)callback; requestedTimer = ms; timerChanges++; return id;
}
void* __imp_SetTimer = set_timer;
static void* MSABI heap_alloc(HANDLE h, DWORD flags, SIZE_T size) {
  (void)h; (void)flags; allocations++; return calloc(1, (size_t)size);
}
static BOOL MSABI heap_free(HANDLE h, DWORD flags, void* p) {
  (void)h; (void)flags; free(p); return TRUE;
}
static HDC MSABI get_dc(HWND w) { (void)w; return (HDC)1; }
static int MSABI release_dc(HWND w, HDC dc) { (void)w; (void)dc; return 1; }
static HDC MSABI create_dc(HDC dc) { return dc; }
static HGDIOBJ MSABI select_object(HDC dc, HGDIOBJ object) {
  (void)dc; (void)object; return (HGDIOBJ)1;
}
static BOOL MSABI delete_object(HGDIOBJ o) { free(o); return TRUE; }
static BOOL MSABI delete_dc(HDC dc) { (void)dc; return TRUE; }
static HBITMAP MSABI create_dib(HDC dc, const BITMAPINFO* info, UINT colors,
                                void** pixels, HANDLE section, DWORD offset) {
  (void)dc; (void)colors; (void)section; (void)offset;
  *pixels = calloc(1, (size_t)info->bmiHeader.biWidth * -info->bmiHeader.biHeight * 4);
  return *pixels;
}
static BOOL MSABI update_window(HWND w, HDC dstDc, const POINT* dst, const SIZE* size,
                                 HDC srcDc, const POINT* src, DWORD key,
                                 const BLENDFUNCTION* blend, DWORD flags) {
  (void)w; (void)key; assert(dst);
  if (!srcDc) {
    assert(!dstDc && !size && !src && !blend && flags == 0);
    moves++;
  } else {
    assert(size && src && blend && flags == ULW_ALPHA);
    uploads++;
  }
  return TRUE;
}
void* __imp_HeapAlloc = heap_alloc;
void* __imp_HeapFree = heap_free;
void* __imp_GetDC = get_dc;
void* __imp_ReleaseDC = release_dc;
void* __imp_CreateCompatibleDC = create_dc;
void* __imp_SelectObject = select_object;
void* __imp_DeleteObject = delete_object;
void* __imp_DeleteDC = delete_dc;
void* __imp_CreateDIBSection = create_dib;
void* __imp_UpdateLayeredWindow = update_window;

static UINT actionBase;
static int menuItems, checkedState;
static HMENU MSABI create_menu(void) { menuItems = 0; return (HMENU)1; }
static BOOL MSABI append_action(HMENU menu, UINT flags, UINT_PTR id, const WCHAR* label) {
  assert(menu == (HMENU)1 && label && *label);
  assert(id == actionBase + menuItems);
  assert((flags & MF_CHECKED) == (menuItems == checkedState ? MF_CHECKED : 0));
  menuItems++;
  return TRUE;
}
void* __imp_CreatePopupMenu = create_menu;
void* __imp_AppendMenuW = append_action;

static RECT lastMonitorRect;
static HMONITOR MSABI monitor_from_rect(const RECT* rect, DWORD flags) {
  (void)flags; lastMonitorRect = *rect; return (HMONITOR)1;
}
void* __imp_MonitorFromRect = monitor_from_rect;
static HMONITOR MSABI monitor_from_window(HWND hwnd, DWORD flags) { (void)hwnd; (void)flags; return (HMONITOR)1; }
static BOOL MSABI monitor_info(HMONITOR monitor, MONITORINFO* info) {
  (void)monitor; info->rcWork = (RECT){-1920, -200, 1920, 1080}; return TRUE;
}
static int MSABI system_metric(int index) { (void)index; return 0; }
void* __imp_MonitorFromWindow = monitor_from_window;
void* __imp_GetMonitorInfoW = monitor_info;
void* __imp_GetSystemMetrics = system_metric;

static BYTE* test_sprite(int frame) {
  BYTE* pixels = calloc(1, SOURCE_W * SOURCE_H * 4);
  assert(pixels != NULL);
  for (int y = 0; y < SOURCE_H; y++) for (int x = 0; x < SOURCE_W; x++) {
    BYTE* p = pixels + (y * SOURCE_W + x) * 4;
    p[0] = (BYTE)x; p[1] = (BYTE)frame; p[2] = (BYTE)y; p[3] = 255;
  }
  return pixels;
}

static void check_heart_silhouette(Pet* pet) {
  int size = pet->surfaceSize;
  int scale = size == 288 ? 2 : 1;
  int width = 17 * scale, left = size / 2 - width / 2;
  int previousWidth = 0;
  pet->loveTicks = 1;
  render_pet(pet);
  for (int y = 0; y < 13 * scale; y++) {
    const BYTE* row = pet->pixels + ((8 + y) * size + left) * 4;
    int spans = 0, painted = 0, previous = 0;
    for (int x = 0; x < width; x++) {
      /* The test sprite has the frame number in every green channel. */
      int ink = row[x * 4 + 1] != pet->frame;
      assert(ink == (row[(width - 1 - x) * 4 + 1] != pet->frame));
      if (ink && !previous) spans++;
      painted += ink;
      previous = ink;
    }
    assert(spans == (y < 3 * scale ? 2 : 1));
    if (y == 4 * scale) assert(painted == width);
    if (y >= 5 * scale && y % scale == 0) assert(painted < previousWidth);
    previousWidth = painted;
  }
  assert(previousWidth == scale);
  pet->loveTicks = 0;
}

/* Put the RLE slot number in the first pixel of each frame. This checks
   the production loader and cache indexing independently of the atlas writer. */
static void check_sprite_slots(void) {
  enum { count = 62, pixels = SOURCE_W * SOURCE_H, header = 28 + count * 8,
         frameBytes = 5 + (pixels - 1 + 126) / 127 };
  size_t bytes = header + count * frameBytes;
  BYTE* blob = calloc(1, bytes);
  assert(blob);
  memcpy(blob, "MKCT", 4);
  const DWORD geometry[] = {2, SOURCE_W, SOURCE_H, 2, 15, 32};
  memcpy(blob + 4, geometry, sizeof(geometry));
  for (int i = 0; i < count; i++) {
    DWORD offset = header + i * frameBytes, length = frameBytes;
    memcpy(blob + 28 + i * 8, &offset, 4);
    memcpy(blob + 32 + i * 8, &length, 4);
    BYTE* p = blob + offset;
    p[0] = 1; p[1] = (BYTE)i; p[4] = 255; p += 5;
    for (int left = pixels - 1; left > 0; left -= 127) *p++ = (BYTE)(128 | int_min(left, 127));
  }
  assert(decode_sprites(blob, bytes));
  for (int cat = 0; cat < 2; cat++) {
    for (int pose = 0; pose < 15; pose++)
      assert(frame_pixels(cat, pose)[0] == 15 * cat + pose);
    for (int i = 0; i < 16; i++)
      assert(frame_pixels(cat, 15+i)[0] == 30+cat*16+i);
  }
  free_sprites(); free(blob);
}

int main(void) {
  check_sprite_slots();
  for (int cat = 0; cat < 2; cat++) {
  uploads = moves = allocations = 0;
  g_settings = (Settings){0};
  g_fullscreenHidden = 0;
  Pet pet = {0};
  pet.id = cat; pet.hwnd = (HWND)1; pet.visible = 1; pet.direction = 1;
  pet.behavior.state = STATE_SIT; pet.frame = 4;
  for (int frame = 0; frame < FRAME_COUNT; frame++) {
    g_frames[cat][frame] = test_sprite(frame);
  }
  for (int i = 0; i < (int)RUN_POSES; i++)
    g_runFrames[cat][i] = test_sprite(64 + cat * RUN_POSES + i);
  int cacheCount = CACHED_FRAMES_PER_CAT;
  for (int sizeIndex = 0; sizeIndex < 3; sizeIndex++) {
    g_settings.sizeIndex = sizeIndex;
    int size = g_sizes[sizeIndex];
    assert(create_pet_surface(&pet, size));
    for (int dir = 0; dir < 2; dir++) for (int slot = 0; slot < cacheCount; slot++) {
      BYTE* cache = pet.frameCache + (dir * cacheCount + slot) * size * size * 4;
      for (int y = 0; y < size; y++) for (int x = 0; x < size; x++) {
        int sx = x * SOURCE_W / size;
        if (dir) sx = SOURCE_W - 1 - sx;
        const BYTE* source = frame_pixels(cat, slot) + ((y * SOURCE_H / size) * SOURCE_W + sx) * 4;
        assert(memcmp(cache + (y * size + x) * 4, source, 4) == 0);
      }
    }
    check_heart_silhouette(&pet);
  }
  render_pet(&pet);
  int before = uploads, allocated = allocations;
  for (int i = 0; i < 100; i++) render_pet(&pet);
  assert(uploads == before && moves == 0);
  pet.x = 12; render_pet(&pet);
  assert(uploads == before && moves == 1);
  pet.loveTicks = 10; render_pet(&pet);
  assert(uploads == before + 1);
  pet.loveTicks = 9; render_pet(&pet);
  assert(uploads == before + 1);
  pet.loveTicks = 0; render_pet(&pet);
  assert(uploads == before + 2);
  /* Every restored pose is cached too: switching never allocates. */
  for (int i = 0; i < FRAME_COUNT; i++) { pet.frame = i; render_pet(&pet); }
  assert(allocations == allocated);
  pet.direction = -1; render_pet(&pet);
  int frozen = uploads + moves;
  g_settings.paused = 1; pet.behavior.state = STATE_WALK;
  for (int i = 0; i < 50; i++) { g_clockAccumulator = (unsigned int)i; render_pet(&pet); }
  assert(uploads + moves == frozen);
  /* Actual reference integration: pause/hide/drag never consume a frame;
     renderer uses the clock's stored frame, including after speed changes. */
  pet.reference = (ReferenceWalk){0}; pet.frame = walk_frames[0];
  pet_behavior_init(&pet.behavior, 100u + cat, 500); pet.motionFresh = 0;
  pet.x = 100; pet.baseY = pet.y = 100; pet.direction = 1;
  g_settings.speedIndex = 1;
  update_reference_walk(&pet, 200);
  assert(pet.reference.slot == 0 && pet.x == 100);
  g_settings.paused = 0; pet.visible = 0;
  update_reference_walk(&pet, 200);
  assert(pet.reference.slot == 0);
  pet.visible = 1; pet.dragging = 1;
  update_reference_walk(&pet, 200);
  assert(pet.reference.slot == 0);
  pet.dragging = 0; g_fullscreenHidden = 1;
  update_reference_walk(&pet, 200);
  assert(pet.reference.slot == 0);
  g_fullscreenHidden = 0;
  for (int n = 0; n < 8; n++) {
    update_reference_walk(&pet, 150);
    assert(pet.reference.slot == (n + 1) % 8);
    assert(pet.frame == walk_frames[(n + 1) % 8]);
    assert(pet.y == 100);
    render_pet(&pet);
    assert(pet.renderedFrame == pet.frame);
  }
  assert(pet.x == 100 + (cat == 1 ? ONYANKOPON_STRIDE : REFERENCE_STRIDE) * g_sizes[g_settings.sizeIndex] / 256);
  /* Both walking speeds hold one complete drawing until the next frame.
     Check every slot, including the last-to-first transition, in both directions. */
  for (int dir = -1; dir <= 1; dir += 2) {
    for (int si = 0; si < 3; si++) for (int speed = 0; speed < 2; speed++) {
      g_settings.sizeIndex = si;
      g_settings.speedIndex = speed;
      pet.direction = dir; pet.x = 300;
      pet.reference = (ReferenceWalk){0};
      pet.frame = 0; render_pet(&pet);
      unsigned int half = REFERENCE_FRAME_UNITS / (2u * g_speeds[speed]);
      for (int slot = 0; slot < WALK_FRAME_COUNT; slot++) {
        int oldX = pet.x, oldUploads = uploads, oldMoves = moves;
        update_reference_walk(&pet, half); render_pet(&pet);
        assert(pet.renderedFrame == slot && pet.pixels[1] == slot);
        assert((pet.x - oldX) * dir > 0 && uploads == oldUploads && moves == oldMoves + 1);
        update_reference_walk(&pet, half); render_pet(&pet);
        int next = (slot + 1) % WALK_FRAME_COUNT;
        assert(pet.renderedFrame == next && pet.pixels[1] == next && uploads == oldUploads + 1);
        assert(pet.pixels[0] == (BYTE)(dir > 0 ? 0 : SOURCE_W - 1));
      }
      assert(pet.reference.slot == 0 && pet.reference.phaseUnits == 0);
    }
  }
  /* Every explicit run and the fast Walk setting use all sixteen poses,
     at the requested pace, including an entire loop facing left. */
  const int firstRun = cacheCount - RUN_POSES;
  for (int speed = 0; speed < 3; speed++) for (int dir = -1; dir <= 1; dir += 2) {
    const int movingStates[] = {STATE_WALK, STATE_RUN};
    for (int which = 0; which < 2; which++) {
      int state = movingStates[which];
      if (state == STATE_WALK && speed < 2) continue;
      g_settings.speedIndex = speed;
      pet.direction = dir; pet.x = 300; pet.reference = (ReferenceWalk){0};
      begin_pet_state(&pet, state); update_reference_walk(&pet, 0); render_pet(&pet);
      assert(pet.renderedFrame == firstRun && pet.pixels[1] == 64 + cat * RUN_POSES);
      int last = 0, transitions = 0;
      int period = 2400 / g_speeds[speed] / (state == STATE_RUN ? 2 : 1);
      for (int ms = 1; ms <= period; ms++) {
        update_reference_walk(&pet, 1);
        int expected = ms * (int)RUN_POSES / period % RUN_POSES;
        if (expected != last) {
          render_pet(&pet); transitions++;
          assert(pet.renderedFrame == firstRun + expected);
          assert(pet.pixels[1] == 64 + cat * RUN_POSES + expected);
          assert(pet.pixels[0] == (BYTE)(dir > 0 ? 0 : SOURCE_W - 1));
          last = expected;
        }
      }
      assert(transitions == RUN_POSES && pet.reference.slot == 0 && pet.reference.phaseUnits == 0);
      assert(pet.x == 300 + dir * (int)(RUN_STRIDE * g_sizes[g_settings.sizeIndex] / 256));
      int afterLoop = pet.x;
      update_reference_walk(&pet, 250); render_pet(&pet);
      assert(pet.renderedFrame == firstRun + 1); /* Even a stalled timer shows the next pose. */
      assert((pet.x - afterLoop) * dir <= (int)(RUN_STRIDE * pet.surfaceSize / (256 * RUN_POSES)) + 1);
      BYTE* cache = pet.frameCache;
      size_t bytes = (size_t)pet.surfaceSize * pet.surfaceSize * 4;
      int cacheIndex = pet.renderedFrame + (dir < 0 ? cacheCount : 0);
      pet.frameCache = NULL; pet.rendered = 0; render_pet(&pet);
      assert(memcmp(pet.pixels, cache + cacheIndex * bytes, bytes) == 0);
      pet.frameCache = cache;
      for (int mode = 0; mode < 4; mode++) {
        g_settings.paused = mode == 0; pet.visible = mode != 1;
        pet.dragging = mode == 2; g_fullscreenHidden = mode == 3;
        ReferenceWalk clock = pet.reference;
        int x = pet.x;
        update_reference_walk(&pet, 100); render_pet(&pet);
        assert(pet.x == x && memcmp(&pet.reference, &clock, sizeof(clock)) == 0);
      }
      g_settings.paused = 0; pet.visible = 1; pet.dragging = 0; g_fullscreenHidden = 0;
    }
  }
  g_settings.speedIndex = 1;
  /* Resting never advances the walking clock or drifts horizontally; pause,
     hide/fullscreen and dragging freeze BOTH state duration and gait phase. */
  const int restStates[] = {STATE_SIT, STATE_SLEEP, STATE_STRETCH, STATE_PAW, STATE_JUMP,
                            STATE_ALERT, STATE_TILT, STATE_BOW, STATE_LOOK, STATE_REVIEW, STATE_TYPE};
  const int restFrames[] = {FRAME_SIT, FRAME_SLEEP, FRAME_STRETCH, FRAME_PAW, FRAME_JUMP,
                            FRAME_ALERT, FRAME_SIT, FRAME_SIT, FRAME_SIT, FRAME_SIT, FRAME_TYPE};
  for (unsigned int i = 0; i < sizeof(restStates) / sizeof(restStates[0]); i++) {
    begin_pet_state(&pet, restStates[i]);
    int restX = pet.x, baseline = pet.baseY;
    ReferenceWalk restClock = pet.reference;
    int restFrame = pet.frame;
    assert(restFrame == restFrames[i]);
    for (int tick = 0; tick < 12; tick++) {
      update_pet(&pet); update_reference_walk(&pet, 200); render_pet(&pet);
      assert(pet.x == restX && pet.baseY == baseline && pet.frame == restFrame);
      assert(memcmp(&pet.reference, &restClock, sizeof(restClock)) == 0);
      if (restStates[i] != STATE_JUMP) assert(pet.y == baseline);
      else assert(pet.y <= baseline);
    }
    for (int mode = 0; mode < 4; mode++) {
      if (mode == 0) g_settings.paused = 1;
      if (mode == 1) pet.visible = 0;
      if (mode == 2) pet.dragging = 1;
      if (mode == 3) g_fullscreenHidden = 1;
      PetBehavior frozenBehavior = pet.behavior;
      int frozenY = pet.y;
      for (int tick = 0; tick < 25; tick++) {
        update_pet(&pet); update_reference_walk(&pet, 250);
        assert(memcmp(&pet.behavior, &frozenBehavior, sizeof(frozenBehavior)) == 0);
        assert(memcmp(&pet.reference, &restClock, sizeof(restClock)) == 0);
        assert(pet.x == restX && pet.y == frozenY && pet.frame == restFrame);
      }
      g_settings.paused = 0; pet.visible = 1; pet.dragging = 0; g_fullscreenHidden = 0;
    }
    unsigned int remaining = pet.behavior.ticksRemaining;
    update_pet(&pet);
    assert(pet.behavior.ticksRemaining == remaining - 1);
    begin_pet_state(&pet, STATE_WALK);
    update_reference_walk(&pet, 250); /* Discard prior resting time. */
    assert(pet.x == restX && pet.y == baseline);
    assert(memcmp(&pet.reference, &restClock, sizeof(restClock)) == 0);
    update_reference_walk(&pet, 150);
    assert(pet.reference.slot == (restClock.slot + 1) % 8);
    assert(pet.frame == pet.reference.slot && pet.x != restX);
  }
  /* Gesture phases share a base sprite. Ensure the compositor receives each
     change exactly once, and that the low-memory rendering path matches. */
  const int gestures[] = {STATE_SIT, STATE_PAW, STATE_TILT, STATE_BOW, STATE_LOOK, STATE_REVIEW, STATE_TYPE};
  size_t imageBytes = (size_t)pet.surfaceSize * pet.surfaceSize * 4;
  BYTE* savedPixels = malloc(imageBytes);
  assert(savedPixels);
  for (unsigned int i = 0; i < sizeof(gestures) / sizeof(gestures[0]); i++) {
    begin_pet_state(&pet, gestures[i]);
    render_pet(&pet);
    int changes = 0;
    while (pet.behavior.ticksRemaining > 1u) {
      int oldPose = pet.renderedGesture, oldUploads = uploads;
      update_pet(&pet);
      int pose = gesture_pose(pet.behavior.state, pet.behavior.elapsedTicks);
      if (pose != oldPose && !changes) memcpy(savedPixels, pet.pixels, imageBytes);
      render_pet(&pet);
      assert(pet.renderedGesture == pose && uploads == oldUploads + (pose != oldPose));
      if (pose != oldPose && !changes && memcmp(savedPixels, pet.pixels, imageBytes)) {
        BYTE* cache = pet.frameCache;
        memcpy(savedPixels, pet.pixels, imageBytes);
        pet.frameCache = NULL; pet.rendered = 0;
        render_pet(&pet);
        assert(memcmp(savedPixels, pet.pixels, imageBytes) == 0);
        pet.frameCache = cache;
        changes++;
      }
    }
    assert(changes);
  }
  free(savedPixels);
  /* Autonomous sleep completes, stretches, then eventually resumes walking. */
  begin_pet_state(&pet, STATE_SLEEP);
  unsigned int sleeping = pet.behavior.ticksRemaining;
  for (unsigned int i = 0; i < sleeping; i++) update_pet(&pet);
  assert(pet.behavior.state == STATE_STRETCH && pet.frame == FRAME_STRETCH);
  int wokeAndWalked = 0;
  for (int i = 0; i < 10000; i++) {
    update_pet(&pet); update_reference_walk(&pet, 50);
    if (pet.behavior.state == STATE_WALK) { wokeAndWalked = 1; break; }
  }
  assert(wokeAndWalked);
  pet.reference = (ReferenceWalk){0}; begin_pet_state(&pet, STATE_WALK);
  /* Fixed per-cat baseline keeps the visible paws within the work area. */
  for (int si = 0; si < 3; si++) {
    int s = g_sizes[si]; g_settings.sizeIndex = si;
    pet.baseY = 2000; clamp_pet_to_work_area(&pet);
    assert(pet.baseY + ground_offset(cat, s) == 1080);
    int originalGround = pet.baseY + ground_offset(cat, s);
    int nextSize = g_sizes[(si + 1) % 3];
    int resizedY = pet.baseY + ground_offset(cat, s) - ground_offset(cat, nextSize);
    assert(resizedY + ground_offset(cat, nextSize) == originalGround);
    assert(ground_offset(cat, 425) == 349);
  }
  /* Select monitor from the intended coordinates, including saved/dragged
     positions, instead of the stale HWND location before first rendering. */
  pet.x = -1700; pet.baseY = 40;
  RECT observedArea; get_work_area(&pet, &observedArea);
  assert(lastMonitorRect.left == -1700 && lastMonitorRect.top == 40);
  assert(lastMonitorRect.right == -1700 + g_sizes[g_settings.sizeIndex]);
  /* Changing speed switches families immediately at the same gait phase. */
  pet.reference.slot = 5; pet.reference.phaseUnits = 150; pet.frame = walk_frames[5];
  ReferenceWalk beforeSpeed = pet.reference;
  g_settings.speedIndex = 2;
  render_pet(&pet); assert(pet.renderedFrame == firstRun + 11);
  int at = pet.x; update_pet(&pet); assert(pet.x == at && pet.frame == walk_frames[5]);
  g_settings.speedIndex = 0; render_pet(&pet);
  assert(pet.renderedFrame == walk_frames[5]);
  assert(memcmp(&pet.reference, &beforeSpeed, sizeof(beforeSpeed)) == 0);
  frozen = uploads + moves;
  pet.visible = 0; pet.frame = 6; render_pet(&pet);
  assert(uploads + moves == frozen);
  destroy_pet_surface(&pet);
  for (int frame = 0; frame < FRAME_COUNT; frame++) free(g_frames[cat][frame]);
  for (int i = 0; i < (int)RUN_POSES; i++) free(g_runFrames[cat][i]);
  }
  /* Test the actual action-menu dispatcher: both cat menus reach every
     action, preserve the other cat, and reject unrelated menu identifiers. */
  g_settings = (Settings){0}; g_fullscreenHidden = 0;
  memset(g_pets, 0, sizeof(g_pets));
  for (int cat = 0; cat < PET_COUNT; cat++) {
    g_pets[cat].id = cat; g_pets[cat].visible = 1;
    g_pets[cat].x = 100 + cat * 10; g_pets[cat].baseY = g_pets[cat].y = 200;
    pet_behavior_init(&g_pets[cat].behavior, cat + 55, 120);
  }
  const UINT actionMenus[] = {ID_YURI_ACTION_BASE, ID_ONY_ACTION_BASE};
  for (int cat = 0; cat < PET_COUNT; cat++) for (int state = STATE_WALK; state < STATE_COUNT; state++) {
    PetBehavior other = g_pets[1-cat].behavior;
    ReferenceWalk clock = g_pets[cat].reference;
    assert(dispatch_pet_action(actionMenus[cat] + state));
    assert(g_pets[cat].behavior.state == state);
    actionBase = actionMenus[cat]; checkedState = state;
    assert(create_actions_menu(cat, actionBase) && menuItems == STATE_COUNT);
    assert(g_pets[cat].frame == pet_behavior_frame(&g_pets[cat].behavior, clock.slot));
    assert(memcmp(&g_pets[cat].reference, &clock, sizeof(clock)) == 0);
    assert(memcmp(&g_pets[1-cat].behavior, &other, sizeof(other)) == 0);
    assert(g_interactionCooldown > 0);
  }
  assert(!dispatch_pet_action(ID_PAUSE));
  assert(!dispatch_pet_action(ID_YURI_ACTION_BASE + STATE_COUNT));
  assert(!dispatch_pet_action(ID_ONY_ACTION_BASE + STATE_COUNT));
  /* Meeting restores alert poses/hearts, but a sleeping cat is undisturbed. */
  begin_pet_state(&g_pets[0], STATE_SLEEP); begin_pet_state(&g_pets[1], STATE_WALK);
  g_interactionCooldown = 0; maybe_start_interaction();
  assert(g_pets[0].behavior.state == STATE_SLEEP && g_pets[1].behavior.state == STATE_WALK);
  begin_pet_state(&g_pets[0], STATE_WALK);
  maybe_start_interaction();
  for (int cat = 0; cat < PET_COUNT; cat++) {
    assert(g_pets[cat].behavior.state == STATE_ALERT && g_pets[cat].frame == FRAME_ALERT);
    assert(g_pets[cat].loveTicks > 0);
    int x = g_pets[cat].x; update_reference_walk(&g_pets[cat], 250); assert(g_pets[cat].x == x);
  }
  /* Rest rendering sleeps longer; walking/running/jumping restores 33ms.
     Repeated timer checks must not reset an unchanged timer. */
  g_controller = (HWND)1; g_timerMs = 0; timerChanges = 0;
  refresh_timer(); assert(requestedTimer == 200 && timerChanges == 1);
  for (int i = 0; i < 20; i++) refresh_timer();
  assert(timerChanges == 1);
  for (int state = STATE_WALK; state < STATE_COUNT; state++) {
    begin_pet_state(&g_pets[0], state); refresh_timer();
    UINT expected = state == STATE_WALK || state == STATE_RUN || state == STATE_JUMP ? TIMER_MS :
                    state == STATE_SLEEP || state == STATE_STRETCH || state == STATE_ALERT ? 200 : SIMULATION_MS;
    assert(requestedTimer == expected);
  }
  g_settings.paused = 1; refresh_timer(); assert(requestedTimer == 200);
  g_settings.paused = 0; g_fullscreenHidden = 1; refresh_timer(); assert(requestedTimer == 200);
  g_fullscreenHidden = 0; g_pets[0].dragging = 1; refresh_timer(); assert(requestedTimer == 200);
  g_pets[0].dragging = 0; g_pets[0].visible = 0; refresh_timer(); assert(requestedTimer == 200);
  g_pets[0].visible = 1; refresh_timer(); assert(requestedTimer == SIMULATION_MS);
  begin_pet_state(&g_pets[1], STATE_WALK); refresh_timer(); assert(requestedTimer == TIMER_MS);
  g_settings.speedIndex = 2;
  begin_pet_state(&g_pets[1], STATE_RUN); refresh_timer(); assert(requestedTimer == RUN_FAST_TIMER_MS);
  begin_pet_state(&g_pets[0], STATE_WALK); refresh_timer(); assert(requestedTimer == RUN_FAST_TIMER_MS);
  puts("renderer: 8 whole walking drawings and 16 gallop poses per cat, phase-preserving gait switches, both directions, walk stride, stationary gestures, freeze/resume, layer cache and adaptive timers PASS");
  return 0;
}
