/* Exercise the real renderer with small Windows API stubs on the build host.
   This validates pixel/cache behavior; it is not a Windows desktop smoke test. */
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "../src/main.c"

static int uploads, moves;
static int allocations;
static int failDib, failSelect, failDc, failScreen, failHeap;
static int liveBitmaps, liveDcs, screenDcs, positions;
static unsigned int requestedTimer;
static int timerChanges;
static UINT_PTR MSABI set_timer(HWND hwnd, UINT_PTR id, UINT ms, void* callback) {
  (void)hwnd; (void)callback; requestedTimer = ms; timerChanges++; return id;
}
void* __imp_SetTimer = set_timer;
static void* MSABI heap_alloc(HANDLE h, DWORD flags, SIZE_T size) {
  (void)h; (void)flags; allocations++;
  if (failHeap && !--failHeap) return NULL;
  return calloc(1, (size_t)size);
}
static BOOL MSABI heap_free(HANDLE h, DWORD flags, void* p) {
  (void)h; (void)flags; free(p); return TRUE;
}
static HDC MSABI get_dc(HWND w) {
  assert(!w);
  if (failScreen && !--failScreen) return NULL;
  screenDcs++;
  return (HDC)1;
}
static int MSABI release_dc(HWND w, HDC dc) {
  assert(!w && dc == (HDC)1 && screenDcs > 0);
  screenDcs--;
  return 1;
}
static HDC MSABI create_dc(HDC dc) {
  assert(dc == (HDC)1);
  if (failDc && !--failDc) return NULL;
  liveDcs++;
  return (HDC)2;
}
static HGDIOBJ MSABI select_object(HDC dc, HGDIOBJ object) {
  assert(dc == (HDC)2 && object);
  return failSelect && !--failSelect ? NULL : (HGDIOBJ)1;
}
static BOOL MSABI delete_object(HGDIOBJ o) { liveBitmaps--; free(o); return TRUE; }
static BOOL MSABI delete_dc(HDC dc) { assert(dc == (HDC)2); liveDcs--; return TRUE; }
static HBITMAP MSABI create_dib(HDC dc, const BITMAPINFO* info, UINT colors,
                                void** pixels, HANDLE section, DWORD offset) {
  (void)dc; (void)colors; (void)section; (void)offset;
  if (failDib && !--failDib) return NULL;
  *pixels = calloc(1, (size_t)info->bmiHeader.biWidth * -info->bmiHeader.biHeight * 4);
  if (*pixels) liveBitmaps++;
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
static RECT workArea = {-1920, -200, 1920, 1080};
static HMONITOR MSABI monitor_from_rect(const RECT* rect, DWORD flags) {
  (void)flags; lastMonitorRect = *rect; return (HMONITOR)1;
}
void* __imp_MonitorFromRect = monitor_from_rect;
static HMONITOR MSABI monitor_from_window(HWND hwnd, DWORD flags) { (void)hwnd; (void)flags; return (HMONITOR)1; }
static BOOL MSABI monitor_info(HMONITOR monitor, MONITORINFO* info) {
  (void)monitor; info->rcWork = workArea; return TRUE;
}
static int MSABI system_metric(int index) { (void)index; return 0; }
void* __imp_MonitorFromWindow = monitor_from_window;
void* __imp_GetMonitorInfoW = monitor_info;
void* __imp_GetSystemMetrics = system_metric;

static unsigned long long nowMs;
static unsigned long long MSABI get_ticks(void) { return nowMs; }
static HWND MSABI no_foreground(void) { return NULL; }
void* __imp_GetTickCount64 = get_ticks;
void* __imp_GetForegroundWindow = no_foreground;
void* __imp_GetShellWindow, *__imp_GetDesktopWindow, *__imp_IsWindowVisible, *__imp_GetWindowRect;
static BOOL MSABI show_window(HWND w, int mode) { (void)w; (void)mode; return TRUE; }
static BOOL MSABI set_position(HWND w, HWND after, int x, int y, int cx, int cy, UINT flags) {
  (void)w; (void)after; (void)x; (void)y; (void)flags;
  assert(cx == cy && cx == g_sizes[g_settings.sizeIndex]);
  positions++;
  return TRUE;
}
static LONG_PTR MSABI set_style(HWND w, int index, LONG_PTR style) {
  (void)w; (void)style; assert(index == GWL_EXSTYLE); return 0;
}
void* __imp_SetWindowLongPtrW = set_style;
void* __imp_ShowWindow = show_window;
void* __imp_SetWindowPos = set_position;
void* __imp_Shell_NotifyIconW, *__imp_LoadIconW;

static int writes;
static BOOL MSABI write_profile(const WCHAR* section, const WCHAR* key,
                                const WCHAR* value, const WCHAR* file) {
  (void)section; (void)file;
  if (writes < 11 && wide_len(key) == 6 && memcmp(key, L"yuri-x", sizeof(L"yuri-x")) == 0)
    assert(wide_len(value) == 4 && memcmp(value, L"-120", sizeof(L"-120")) == 0);
  writes++;
  return TRUE;
}
void* __imp_WritePrivateProfileStringW = write_profile;
/* settings_test.c covers the failure paths. Use a new profile here. */
static DWORD MSABI no_file(const WCHAR* path) { (void)path; return INVALID_FILE_ATTRIBUTES; }
static DWORD MSABI file_missing(void) { return ERROR_FILE_NOT_FOUND; }
static UINT MSABI new_profile(const WCHAR* dir, const WCHAR* prefix, UINT id, WCHAR* path) {
  (void)dir; (void)prefix; (void)id; wide_copy(path, L"test.tmp", 640); return 1;
}
static BOOL MSABI commit_profile(const WCHAR* src, const WCHAR* dst, DWORD flags) {
  (void)src; (void)dst; (void)flags; return TRUE;
}
void* __imp_GetFileAttributesW = no_file;
void* __imp_GetLastError = file_missing;
void* __imp_GetTempFileNameW = new_profile;
void* __imp_MoveFileExW = commit_profile;
void* __imp_CopyFileW, *__imp_DeleteFileW;

static void check_settings_lifetime(void) {
  /* A controller can be destroyed before the second window is ready. */
  wide_copy(g_settingsPath, L"test.ini", 640);
  g_pets[0].motion.x = -120;
  save_settings();
  assert(writes == 0);
  g_settings.yuriX = -120;
  g_settings.yuriY = 40;
  RECT savedArea = workArea;
  workArea = (RECT){0};
  init_pet_positions();
  save_settings();
  assert(!g_positionsReady && !writes && g_pets[0].motion.x == -120);
  workArea = savedArea;
  init_pet_positions();
  save_settings();
  assert(writes == 11);
  WCHAR number[12];
  int_to_wide(-2147483647 - 1, number, 12);
  assert(memcmp(number, L"-2147483648", sizeof(number)) == 0);
}

static void check_resume_clock(void) {
  g_settings = (Settings){.autoHideFullscreen = 1};
  memset(g_pets, 0, sizeof(g_pets));
  Pet* pet = &g_pets[0];
  pet->visible = 1;
  begin_pet_state(pet, STATE_SIT);
  g_fullscreenHidden = 1;
  for (nowMs = 200; nowMs <= 600; nowMs += 200) update_all();
  assert(!g_fullscreenHidden);
  assert(pet->motion.behavior.elapsedTicks == 0);
  nowMs = 640; update_all();
  g_settings.paused = 1;
  nowMs = 659; update_all();
  g_settings.paused = 0;
  nowMs = 669; update_all();
  assert(pet->motion.behavior.elapsedTicks == 1);
  g_pets[1].visible = 1;
  begin_pet_state(&g_pets[1], STATE_SLEEP);
  pet->dragging = 1;
  nowMs += 141; update_all();
  pet->dragging = 0;
  nowMs += 9; update_all();
  assert(pet->motion.behavior.elapsedTicks == 1 && g_pets[1].motion.behavior.elapsedTicks == 3);
  nowMs += 41; update_all();
  assert(pet->motion.behavior.elapsedTicks == 2);
  pet->visible = 0;
  nowMs += 149; update_all();
  pet->visible = 1;
  nowMs += 1; update_all();
  assert(pet->motion.behavior.elapsedTicks == 2);
}

/* Drive the production simulator for a single active pet, without a meeting. */
static void update_pet(Pet* pet) {
  PetMotion other = {0};
  Meeting clock = {0};
  motion_simulate(&pet->motion, &other, &clock, pet_active(pet), 0,
                  g_sizes[g_settings.sizeIndex], SIMULATION_MS);
}

static Pet* reset_interaction(void) {
  g_settings = (Settings){.sizeIndex = 1, .speedIndex = 1};
  g_fullscreenHidden = g_meeting.cooldown = g_meeting.elapsed = 0;
  g_lastUpdateMs = nowMs;
  for (int i = 0; i < PET_COUNT; i++) {
    Pet* pet = &g_pets[i];
    *pet = (Pet){.id = i, .visible = 1, .motion = {.x = 100 + i * 10, .y = 100, .baseY = 100, .direction = 1}};
    pet_behavior_init(&pet->motion.behavior, i + 1, 120);
  }
  return &g_pets[0];
}

static void check_meeting_clock(void) {
  /* The first meeting is at 50 ms. The new action owns the next 33 ms,
     whether the timer delivers one interval or two. */
  for (int split = 0; split <= 83; split++) {
    Pet* a = reset_interaction();
    update_simulation(split);
    update_simulation(83 - split);
    assert(a->motion.behavior.state == STATE_ALERT && a->motion.behaviorMs == 33 && g_pets[1].motion.behaviorMs == 33);
    update_simulation(17);
    assert(a->motion.behavior.elapsedTicks == 1 && a->motion.loveTicks == 63 && g_meeting.cooldown == 599);
  }

  /* A previous drag can put the pair clock ahead of either individual.
     With this seed the walk would end in a sit at t=50 if uninterrupted. */
  Pet* a = reset_interaction();
  a->motion.behavior.randomState = 1;
  a->motion.behavior.ticksRemaining = 1;
  g_pets[1].motion.behaviorMs = 25;
  g_meeting.elapsed = 49;
  update_simulation(50);
  assert(a->motion.behavior.state == STATE_ALERT && a->motion.behaviorMs == 49 && a->motion.loveTicks == 64);
  assert(g_pets[1].motion.behaviorMs == 49 && g_pets[1].motion.behavior.elapsedTicks == 0);
  update_simulation(1);
  assert(a->motion.behavior.elapsedTicks == 1 && g_pets[1].motion.behavior.elapsedTicks == 1);

  /* At equal deadlines, individual state changes still precede the meeting. */
  a = reset_interaction();
  a->motion.behavior.randomState = 1;
  a->motion.behavior.ticksRemaining = 1;
  update_simulation(50);
  assert(a->motion.behavior.state == STATE_SIT && g_meeting.cooldown == 0);
}

static void check_menu_motion(void) {
  const int actions[] = {STATE_WALK, STATE_RUN};
  for (int i = 0; i < 2; i++) {
    Pet* pet = reset_interaction();
    g_pets[1].visible = 0;
    begin_pet_state(pet, STATE_SLEEP);
    nowMs += 200;
    handle_menu(ID_YURI_ACTION_BASE + actions[i]);
    assert(pet->motion.x == 100 && pet->motion.reference.phaseUnits == 0);
    nowMs += 33;
    update_all();
    assert(pet->motion.reference.phaseUnits == (i ? 132u : 66u) && pet->motion.x == (i ? 106 : 101));
  }
}

static POINT cursor;
static HWND captured;
static int failCapture, failPosition;
static LONG_PTR MSABI pet_data(HWND window, int index) {
  if (index == GWL_EXSTYLE) return 0;
  assert(window == (HWND)1 && index == GWLP_USERDATA);
  return (LONG_PTR)&g_pets[0];
}
static HWND MSABI set_capture(HWND window) {
  HWND previous = captured;
  if (!failCapture) captured = window;
  return previous;
}
static HWND MSABI get_capture(void) { return captured; }
static BOOL MSABI cursor_pos(POINT* point) { *point = cursor; return TRUE; }
static BOOL MSABI screen_position(HWND window, POINT* point) {
  assert(window == (HWND)1);
  if (failPosition) return FALSE;
  point->x += g_pets[0].motion.x;
  point->y += g_pets[0].motion.y;
  return TRUE;
}
void* __imp_GetWindowLongPtrW = pet_data;
void* __imp_SetCapture = set_capture;
void* __imp_GetCapture = get_capture;
void* __imp_GetCursorPos = cursor_pos;
void* __imp_ClientToScreen = screen_position;

static void mouse_event(UINT msg, int x, int y) {
  cursor = (POINT){x, y};
  DWORD client = (WORD)(x - g_pets[0].motion.x) | ((DWORD)(WORD)(y - g_pets[0].motion.y) << 16);
  PetProc((HWND)1, msg, 0, client);
}

static void check_drag_coordinates(void) {
  Pet* pet = reset_interaction();
  mouse_event(WM_LBUTTONDOWN, 150, 150);
  mouse_event(WM_MOUSEMOVE, 152, 148);
  assert(pet->dragging && !pet->dragMoved && pet->motion.x == 100 && pet->motion.baseY == 100);
  mouse_event(WM_LBUTTONUP, 152, 148);
  assert(pet->motion.behavior.state == STATE_PAW && pet->motion.x == 100 && pet->motion.y == 100);

  /* The last motion can arrive only in the release message. */
  pet = reset_interaction();
  mouse_event(WM_LBUTTONDOWN, 150, 150);
  mouse_event(WM_LBUTTONUP, -50, 153);
  assert(!pet->dragging && pet->dragMoved && pet->motion.behavior.state == STATE_WALK);
  assert(pet->motion.x == -100 && pet->motion.baseY == 103 && !pet->motion.loveTicks);

  pet = reset_interaction();
  g_settings.paused = 1;
  mouse_event(WM_LBUTTONDOWN, 150, 150);
  mouse_event(WM_MOUSEMOVE, 153, 150);
  assert(pet->dragMoved && pet->motion.x == 103);
  mouse_event(WM_LBUTTONUP, 151, 151);
  assert(pet->motion.x == 101 && pet->motion.baseY == 101 && pet->motion.behavior.state == STATE_WALK);

  pet = reset_interaction();
  failCapture = 1;
  mouse_event(WM_LBUTTONDOWN, 150, 150);
  failCapture = 0;
  assert(!pet->dragging && !captured);
  mouse_event(WM_LBUTTONUP, 150, 150);
  assert(pet->motion.behavior.state == STATE_WALK && !pet->motion.loveTicks);

  /* A failed conversion on button-up cancels without inventing a click. */
  mouse_event(WM_LBUTTONDOWN, 150, 150);
  assert(pet->dragging);
  failPosition = 1;
  mouse_event(WM_LBUTTONUP, 150, 150);
  failPosition = 0;
  assert(!pet->dragging && !captured && !pet->motion.loveTicks && pet->motion.x == 100);
  g_settings.clickThrough = 1;
  mouse_event(WM_LBUTTONDOWN, 150, 150);
  assert(!pet->dragging && !captured);
}

static void check_queued_double_click(void) {
  /* A queued message can outlive visibility, capture or a menu change. */
  for (int mode = 0; mode < 6; mode++) {
    Pet* pet = reset_interaction();
    g_settings.clickThrough = mode == 0;
    g_settings.paused = mode == 1;
    g_fullscreenHidden = mode == 2;
    pet->visible = mode != 3;
    pet->dragging = mode == 4;
    mouse_event(WM_LBUTTONDBLCLK, 150, 150);
    assert(pet->motion.behavior.state == (mode == 5 ? STATE_JUMP : STATE_WALK));
    assert(pet->motion.loveTicks == (mode == 5 ? 90 : 0));
  }
}

static int releases;
static BOOL MSABI release_capture(void) {
  captured = NULL;
  releases++;
  assert(!g_pets[0].dragging);
  end_drag(&g_pets[0], WM_CAPTURECHANGED);
  return TRUE;
}
void* __imp_ReleaseCapture = release_capture;

static void check_drag_exit(void) {
  Pet* pet = &g_pets[0];
  const UINT messages[] = {WM_CANCELMODE, WM_CAPTURECHANGED, WM_LBUTTONUP, WM_LBUTTONUP};
  for (int i = 0; i < 4; i++) {
    pet->dragging = 1;
    pet->dragMoved = i == 2;
    int before = writes;
    end_drag(pet, messages[i]);
    assert(!pet->dragging && writes == before + 11);
    assert(pet->motion.behavior.state == (i == 3 ? STATE_PAW : STATE_SIT));
    assert(pet->motion.loveTicks == (i == 3 ? 70 : 0));
  }
  assert(releases == 3);
}

/* Other imports reachable through the window procedures. */
void* __imp_PostMessageW, *__imp_SetForegroundWindow, *__imp_DestroyMenu, *__imp_TrackPopupMenu;
void* __imp_RegCreateKeyExW, *__imp_RegQueryValueExW, *__imp_RegCloseKey, *__imp_RegSetValueExW;
void* __imp_GetModuleFileNameW, *__imp_RegDeleteValueW, *__imp_MessageBoxIndirectW;
void* __imp_DestroyWindow, *__imp_PostQuitMessage, *__imp_KillTimer;
static LRESULT MSABI default_proc(HWND w, UINT msg, WPARAM wp, LPARAM lp) {
  (void)w; (void)msg; (void)wp; (void)lp;
  return 0;
}
void* __imp_DefWindowProcW = default_proc;

static void check_display_change(void) {
  const UINT displayChange = 0x007e, settingChange = 0x001a, setWorkArea = 0x002f;
  RECT original = workArea;
  int before = writes;
  g_settings = (Settings){.sizeIndex = 1, .paused = 1};
  Pet* a = &g_pets[0], *b = &g_pets[1];
  *a = (Pet){.visible = 1, .motion = {.x = -1600, .baseY = 870, .direction = -1}};
  *b = (Pet){.id = 1, .motion = {.x = 1400, .baseY = 900, .direction = 1}};
  begin_pet_state(a, STATE_JUMP);
  a->motion.behavior.elapsedTicks = JUMP_TICKS / 2;
  a->motion.behaviorMs = 27;
  a->motion.y = a->motion.baseY - 74;
  begin_pet_state(b, STATE_SLEEP);
  PetBehavior jump = a->motion.behavior, sleep = b->motion.behavior;
  workArea = (RECT){0, 0, 1280, 720};
  g_positionsReady = 0;
  ControllerProc(NULL, displayChange, 0, 0);
  assert(a->motion.x == -1600 && b->motion.x == 1400);
  g_positionsReady = 1;
  ControllerProc(NULL, displayChange, 0, 0);
  assert(a->motion.x == 0 && a->motion.baseY == 720 - 184 && a->motion.y == a->motion.baseY - 74);
  assert(b->motion.x == 1280 - 224 && b->motion.baseY == 720 - 184 && b->motion.y == b->motion.baseY);
  assert(!b->visible && a->motion.direction == -1 && b->motion.direction == 1);

  workArea = (RECT){-1280, -100, 0, 600};
  b->dragging = 1;
  ControllerProc(NULL, settingChange, 42, 0);
  assert(a->motion.x == 0); /* Unrelated system setting. */
  ControllerProc(NULL, settingChange, setWorkArea, 0);
  assert(a->motion.x == -224 && a->motion.baseY == 600 - 184);
  assert(b->motion.x == 1056 && b->dragging);
  b->dragging = 0;
  a->motion.x = -600;
  ControllerProc(NULL, displayChange, 0, 0);
  assert(a->motion.x == -600 && b->motion.x == -224);
  workArea = (RECT){0};
  ControllerProc(NULL, displayChange, 0, 0);
  assert(a->motion.x == -600 && b->motion.x == -224 && a->motion.baseY == 416);
  assert(!memcmp(&a->motion.behavior, &jump, sizeof(jump)) && a->motion.behaviorMs == 27);
  assert(!memcmp(&b->motion.behavior, &sleep, sizeof(sleep)) && writes == before);
  g_settings.paused = 0;
  begin_pet_state(a, STATE_WALK);
  a->motion.motionFresh = 0;
  update_reference_walk(a, 150);
  assert(a->motion.x == -600 && a->motion.reference.slot == 0 && a->motion.reference.phaseUnits == 0);
  workArea = original;
}

static void check_resize_failure(Pet* pet) {
  BYTE* original = pet->surface.pixels;
  BYTE* cache = pet->frameCache;
  int size = pet->surface.size;
  failDib = 1;
  assert(!create_pet_surface(pet, size + 1));
  failDib = 0;
  assert(pet->surface.pixels == original && pet->surface.size == size && liveBitmaps == 1);
  failSelect = 1;
  assert(!create_pet_surface(pet, size + 1));
  failSelect = 0;
  assert(pet->surface.pixels == original && pet->frameCache == cache && liveBitmaps == 1);
}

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
  int size = pet->surface.size;
  int scale = size == 288 ? 2 : 1;
  int width = 17 * scale, left = size / 2 - width / 2;
  int previousWidth = 0;
  pet->motion.loveTicks = 1;
  render_pet(pet);
  for (int y = 0; y < 13 * scale; y++) {
    const BYTE* row = pet->surface.pixels + ((8 + y) * size + left) * 4;
    int spans = 0, painted = 0, previous = 0;
    for (int x = 0; x < width; x++) {
      /* The test sprite has the frame number in every green channel. */
      int ink = row[x * 4 + 1] != pet->motion.frame;
      assert(ink == (row[(width - 1 - x) * 4 + 1] != pet->motion.frame));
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
  pet->motion.loveTicks = 0;
}

static void open_test_windows(void) {
  reset_interaction();
  for (int i = 0; i < PET_COUNT; i++) {
    Pet* pet = &g_pets[i];
    pet->hwnd = (HWND)(LONG_PTR)(i + 1);
    assert(create_pet_surface(pet, 224));
    render_pet(pet);
  }
}

static void close_test_windows(void) {
  for (int i = 0; i < PET_COUNT; i++) {
    destroy_pet_surface(&g_pets[i]);
    g_pets[i].hwnd = NULL;
  }
  assert(!liveBitmaps && !liveDcs && !screenDcs);
}

static void check_resize_menu(void) {
  open_test_windows();
  g_settings.paused = 1;
  Pet original[PET_COUNT];
  memcpy(original, g_pets, sizeof(original));
  int before = writes, positioned = positions, sent = uploads;
  int* failures[] = {&failDib, &failSelect, &failDc, &failScreen};
  for (int i = 0; i < 4; i++) for (int target = 2; target >= 1; target--) {
    *failures[i] = target;
    handle_menu(ID_SIZE_LARGE);
    assert(!*failures[i]);
    assert(g_settings.sizeIndex == 1 && writes == before && positions == positioned && uploads == sent);
    assert(liveBitmaps == 2 && liveDcs == 2 && !screenDcs);
    for (int j = 0; j < PET_COUNT; j++) {
      Pet* p = &g_pets[j];
      assert(p->motion.x == original[j].motion.x && p->motion.y == original[j].motion.y);
      assert(p->motion.baseY == original[j].motion.baseY);
      assert(p->surface.pixels == original[j].surface.pixels && p->frameCache == original[j].frameCache);
      assert(p->surface.size == 224 && p->rendered);
    }
  }

  /* A cache miss is recoverable. Both surfaces must still be rendered. */
  failHeap = 1;
  handle_menu(ID_SIZE_LARGE);
  assert(g_settings.sizeIndex == 2 && writes == before + 11 && uploads == sent + 2);
  assert(!g_pets[0].frameCache && g_pets[1].frameCache);
  for (int j = 0; j < PET_COUNT; j++) {
    Pet* p = &g_pets[j];
    assert(p->motion.x == original[j].motion.x - 32);
    assert(p->motion.baseY + 237 == original[j].motion.baseY + 184);
    assert(p->rendered && p->surface.size == 288 && p->surface.pixels[0] == 15 * j);
  }
  handle_menu(ID_SIZE_NORMAL);
  assert(g_pets[0].frameCache && g_pets[0].motion.x == 100 && g_pets[0].motion.baseY == 100);
  int allocated = allocations;
  handle_menu(ID_SIZE_NORMAL);
  assert(allocations == allocated);
  handle_menu(ID_ONY_VISIBLE);
  handle_menu(ID_SIZE_SMALL);
  assert(!g_pets[1].visible && g_pets[1].surface.size == 176 && !g_pets[1].rendered);
  handle_menu(ID_ONY_VISIBLE);
  assert(g_pets[1].rendered && g_pets[1].surface.pixels[0] == 15);
  close_test_windows();
}

static void check_drag_interruptions(void) {
  const UINT commands[] = {ID_YURI_VISIBLE, ID_CLICK_THROUGH, ID_RESET_POSITIONS, ID_SIZE_SMALL};
  for (int i = 0; i < 4; i++) {
    open_test_windows();
    Pet* pet = &g_pets[0];
    int before = writes, released = releases;
    mouse_event(WM_LBUTTONDOWN, 150, 150);
    if (i != 1) mouse_event(WM_MOUSEMOVE, 180, 180);
    assert(pet->dragging && captured == pet->hwnd);
    handle_menu(commands[i]);
    assert(!pet->dragging && !captured && releases == released + 1);
    assert(writes == before + 11);
    int x = pet->motion.x, y = pet->motion.baseY;
    if (i == 2) assert(x == workArea.left + 70 && y == workArea.bottom - 184);
    if (i == 3) assert(x == 154 && y == 130 + 184 - 145);
    mouse_event(WM_MOUSEMOVE, 250, 260);
    mouse_event(WM_LBUTTONUP, 250, 260);
    assert(pet->motion.x == x && pet->motion.baseY == y && !pet->motion.loveTicks && writes == before + 11);
    close_test_windows();
  }
  open_test_windows();
  mouse_event(WM_LBUTTONDOWN, 150, 150);
  failDib = 2;
  handle_menu(ID_SIZE_LARGE);
  assert(g_pets[0].dragging && captured == g_pets[0].hwnd && g_settings.sizeIndex == 1);
  g_fullscreenHidden = 1;
  update_visibility();
  assert(!captured && !g_pets[0].dragging);
  g_fullscreenHidden = 0;
  update_visibility();
  mouse_event(WM_LBUTTONDOWN, 150, 150);
  mouse_event(WM_MOUSEMOVE, 3000, 3000);
  ControllerProc(NULL, WM_QUERYENDSESSION, 0, 0);
  assert(!captured && !g_pets[0].dragging);
  assert(g_pets[0].motion.x == workArea.right - 224 && g_pets[0].motion.baseY == workArea.bottom - 184);
  mouse_event(WM_LBUTTONDOWN, 1800, 960);
  captured = (HWND)2; /* Capture has already transferred to another window. */
  PetProc(g_pets[0].hwnd, WM_CLOSE, 0, 0);
  assert(captured == (HWND)2 && !g_pets[0].dragging && !g_pets[0].visible);
  captured = NULL;
  close_test_windows();
}

static void check_recall(void) {
  Pet* pet = reset_interaction();
  RECT original = workArea;
  g_settings.paused = 1;
  g_pets[1].visible = 0;
  begin_pet_state(pet, STATE_JUMP);
  pet->motion.behavior.elapsedTicks = JUMP_TICKS / 2;
  pet->motion.y = pet->motion.baseY - 74;
  int before = writes;
  workArea = (RECT){0};
  handle_menu(ID_RESET_POSITIONS);
  assert(pet->motion.x == 100 && pet->motion.baseY == 100 && pet->motion.y == 26 && writes == before);
  assert(!g_pets[1].visible && g_pets[1].motion.x == 110);
  workArea = original;
  handle_menu(ID_RESET_POSITIONS);
  assert(g_pets[1].visible && writes == before + 11);
  assert(pet->motion.baseY == original.bottom - 184 && pet->motion.y == pet->motion.baseY - 74);
  assert(pet->motion.behavior.elapsedTicks == JUMP_TICKS / 2);
  workArea = (RECT){-150, -120, -50, -20};
  handle_menu(ID_RESET_POSITIONS);
  assert(pet->motion.x == -150 && g_pets[1].motion.x == -150 && pet->motion.baseY == -120);
  workArea = original;
}

/* Put the RLE slot number in the first pixel of each frame. This checks
   the production loader and cache indexing independently of the atlas writer. */
static void check_sprite_slots(void) {
  enum { count = 62, pixels = SOURCE_W * SOURCE_H, header = 28 + count * 8,
         frameBytes = 5 + (pixels - 1 + 126) / 127 };
  size_t bytes = header + count * frameBytes;
  BYTE* blob = calloc(1, bytes + 1);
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
  /* Exercise the two-window code against these independently tagged slots. */
  check_resize_menu();
  check_drag_interruptions();
  free_sprites();
  assert(!decode_sprites(blob, bytes - 1)); /* Truncated last frame. */
  assert(!decode_sprites(blob, header - 1));
  DWORD originalOffset, firstOffset;
  memcpy(&originalOffset, blob + 36, 4);
  memcpy(&firstOffset, blob + 28, 4);
  memcpy(blob + 36, &firstOffset, 4); /* Two slots alias one valid payload. */
  assert(!decode_sprites(blob, bytes));
  memcpy(blob + 36, &originalOffset, 4);
  assert(!decode_sprites(blob, bytes + 1)); /* Unreferenced trailing data. */
  assert(!g_spriteMemory && !g_frames[0][0] && !g_runFrames[1][15]);
  assert(decode_sprites(blob, bytes));
  free_sprites();
  blob[bytes-1] = 0;
  assert(!decode_sprites(blob, bytes));
  assert(!g_spriteMemory && !g_frames[0][0] && !g_runFrames[1][15]);
  free(blob);
}

int main(void) {
  check_settings_lifetime();
  check_resume_clock();
  check_drag_exit();
  check_drag_coordinates();
  check_queued_double_click();
  check_menu_motion();
  check_meeting_clock();
  check_display_change();
  check_recall();
  check_sprite_slots();
  for (int cat = 0; cat < 2; cat++) {
  uploads = moves = allocations = 0;
  g_settings = (Settings){0};
  g_fullscreenHidden = 0;
  Pet pet = {0};
  pet.id = cat; pet.hwnd = (HWND)1; pet.visible = 1; pet.motion.direction = 1;
  pet.motion.behavior.state = STATE_SIT; pet.motion.frame = 4;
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
    if (!sizeIndex) check_resize_failure(&pet);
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
  pet.motion.x = 12; render_pet(&pet);
  assert(uploads == before && moves == 1);
  pet.motion.loveTicks = 10; render_pet(&pet);
  assert(uploads == before + 1);
  pet.motion.loveTicks = 9; render_pet(&pet);
  assert(uploads == before + 1);
  pet.motion.loveTicks = 0; render_pet(&pet);
  assert(uploads == before + 2);
  /* Every restored pose is cached too: switching never allocates. */
  for (int i = 0; i < FRAME_COUNT; i++) { pet.motion.frame = i; render_pet(&pet); }
  assert(allocations == allocated);
  pet.motion.direction = -1; render_pet(&pet);
  int frozen = uploads + moves;
  g_settings.paused = 1; pet.motion.behavior.state = STATE_WALK;
  for (int i = 0; i < 50; i++) { pet.motion.behaviorMs = (unsigned int)i; render_pet(&pet); }
  assert(uploads + moves == frozen);
  /* Actual reference integration: pause/hide/drag never consume a frame;
     renderer uses the clock's stored frame, including after speed changes. */
  pet.motion.reference = (ReferenceWalk){0}; pet.motion.frame = walk_frames[0];
  pet_behavior_init(&pet.motion.behavior, 100u + cat, 500); pet.motion.motionFresh = 0;
  pet.motion.x = 100; pet.motion.baseY = pet.motion.y = 100; pet.motion.direction = 1;
  g_settings.speedIndex = 1;
  update_reference_walk(&pet, 200);
  assert(pet.motion.reference.slot == 0 && pet.motion.x == 100);
  g_settings.paused = 0; pet.visible = 0;
  update_reference_walk(&pet, 200);
  assert(pet.motion.reference.slot == 0);
  pet.visible = 1; pet.dragging = 1;
  update_reference_walk(&pet, 200);
  assert(pet.motion.reference.slot == 0);
  pet.dragging = 0; g_fullscreenHidden = 1;
  update_reference_walk(&pet, 200);
  assert(pet.motion.reference.slot == 0);
  g_fullscreenHidden = 0;
  for (int n = 0; n < 8; n++) {
    update_reference_walk(&pet, 150);
    assert(pet.motion.reference.slot == (n + 1) % 8);
    assert(pet.motion.frame == walk_frames[(n + 1) % 8]);
    assert(pet.motion.y == 100);
    render_pet(&pet);
    assert(pet.renderedFrame == pet.motion.frame);
  }
  int stride = cat == 1 ? ONYANKOPON_STRIDE : REFERENCE_STRIDE;
  assert(pet.motion.x == 100 + stride * g_sizes[g_settings.sizeIndex] / 256);
  /* Both walking speeds hold one complete drawing until the next frame.
     Check every slot, including the last-to-first transition, in both directions. */
  for (int dir = -1; dir <= 1; dir += 2) {
    for (int si = 0; si < 3; si++) for (int speed = 0; speed < 2; speed++) {
      g_settings.sizeIndex = si;
      g_settings.speedIndex = speed;
      pet.motion.direction = dir; pet.motion.x = 300;
      pet.motion.reference = (ReferenceWalk){0};
      pet.motion.frame = 0; render_pet(&pet);
      unsigned int half = REFERENCE_FRAME_UNITS / (2u * (speed + 1));
      for (int slot = 0; slot < WALK_FRAME_COUNT; slot++) {
        int oldX = pet.motion.x, oldUploads = uploads, oldMoves = moves;
        update_reference_walk(&pet, half); render_pet(&pet);
        assert(pet.renderedFrame == slot && pet.surface.pixels[1] == slot);
        assert((pet.motion.x - oldX) * dir > 0 && uploads == oldUploads && moves == oldMoves + 1);
        update_reference_walk(&pet, half); render_pet(&pet);
        int next = (slot + 1) % WALK_FRAME_COUNT;
        assert(pet.renderedFrame == next && pet.surface.pixels[1] == next && uploads == oldUploads + 1);
        assert(pet.surface.pixels[0] == (BYTE)(dir > 0 ? 0 : SOURCE_W - 1));
      }
      assert(pet.motion.reference.slot == 0 && pet.motion.reference.phaseUnits == 0);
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
      pet.motion.direction = dir; pet.motion.x = 300; pet.motion.reference = (ReferenceWalk){0};
      begin_pet_state(&pet, state); update_reference_walk(&pet, 0); render_pet(&pet);
      assert(pet.renderedFrame == firstRun && pet.surface.pixels[1] == 64 + cat * RUN_POSES);
      int last = 0, transitions = 0;
      int period = 2400 / (speed + 1) / (state == STATE_RUN ? 2 : 1);
      for (int ms = 1; ms <= period; ms++) {
        update_reference_walk(&pet, 1);
        int expected = ms * (int)RUN_POSES / period % RUN_POSES;
        if (expected != last) {
          render_pet(&pet); transitions++;
          assert(pet.renderedFrame == firstRun + expected);
          assert(pet.surface.pixels[1] == 64 + cat * RUN_POSES + expected);
          assert(pet.surface.pixels[0] == (BYTE)(dir > 0 ? 0 : SOURCE_W - 1));
          last = expected;
        }
      }
      assert(transitions == RUN_POSES && pet.motion.reference.slot == 0 && pet.motion.reference.phaseUnits == 0);
      assert(pet.motion.x == 300 + dir * (int)(RUN_STRIDE * g_sizes[g_settings.sizeIndex] / 256));
      int afterLoop = pet.motion.x;
      update_reference_walk(&pet, 250); render_pet(&pet);
      assert(pet.renderedFrame == firstRun + 1); /* Even a stalled timer shows the next pose. */
      assert((pet.motion.x - afterLoop) * dir <= (int)(RUN_STRIDE * pet.surface.size / (256 * RUN_POSES)) + 1);
      BYTE* cache = pet.frameCache;
      size_t bytes = (size_t)pet.surface.size * pet.surface.size * 4;
      int cacheIndex = pet.renderedFrame + (dir < 0 ? cacheCount : 0);
      pet.frameCache = NULL; pet.rendered = 0; render_pet(&pet);
      assert(memcmp(pet.surface.pixels, cache + cacheIndex * bytes, bytes) == 0);
      pet.frameCache = cache;
      for (int mode = 0; mode < 4; mode++) {
        g_settings.paused = mode == 0; pet.visible = mode != 1;
        pet.dragging = mode == 2; g_fullscreenHidden = mode == 3;
        ReferenceWalk clock = pet.motion.reference;
        int x = pet.motion.x;
        update_reference_walk(&pet, 100); render_pet(&pet);
        assert(pet.motion.x == x && memcmp(&pet.motion.reference, &clock, sizeof(clock)) == 0);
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
    int restX = pet.motion.x, baseline = pet.motion.baseY;
    ReferenceWalk restClock = pet.motion.reference;
    int restFrame = pet.motion.frame;
    assert(restFrame == restFrames[i]);
    for (int tick = 0; tick < 12; tick++) {
      update_pet(&pet); update_reference_walk(&pet, 200); render_pet(&pet);
      assert(pet.motion.x == restX && pet.motion.baseY == baseline && pet.motion.frame == restFrame);
      assert(memcmp(&pet.motion.reference, &restClock, sizeof(restClock)) == 0);
      if (restStates[i] != STATE_JUMP) assert(pet.motion.y == baseline);
      else assert(pet.motion.y <= baseline);
    }
    for (int mode = 0; mode < 4; mode++) {
      if (mode == 0) g_settings.paused = 1;
      if (mode == 1) pet.visible = 0;
      if (mode == 2) pet.dragging = 1;
      if (mode == 3) g_fullscreenHidden = 1;
      PetBehavior frozenBehavior = pet.motion.behavior;
      int frozenY = pet.motion.y;
      for (int tick = 0; tick < 25; tick++) {
        update_pet(&pet); update_reference_walk(&pet, 250);
        assert(memcmp(&pet.motion.behavior, &frozenBehavior, sizeof(frozenBehavior)) == 0);
        assert(memcmp(&pet.motion.reference, &restClock, sizeof(restClock)) == 0);
        assert(pet.motion.x == restX && pet.motion.y == frozenY && pet.motion.frame == restFrame);
      }
      g_settings.paused = 0; pet.visible = 1; pet.dragging = 0; g_fullscreenHidden = 0;
    }
    unsigned int remaining = pet.motion.behavior.ticksRemaining;
    update_pet(&pet);
    assert(pet.motion.behavior.ticksRemaining == remaining - 1);
    begin_pet_state(&pet, STATE_WALK);
    update_reference_walk(&pet, 250); /* Discard prior resting time. */
    assert(pet.motion.x == restX && pet.motion.y == baseline);
    assert(memcmp(&pet.motion.reference, &restClock, sizeof(restClock)) == 0);
    update_reference_walk(&pet, 150);
    assert(pet.motion.reference.slot == (restClock.slot + 1) % 8);
    assert(pet.motion.frame == pet.motion.reference.slot && pet.motion.x != restX);
  }
  /* Gesture phases share a base sprite. Ensure the compositor receives each
     change exactly once, and that the low-memory rendering path matches. */
  const int gestures[] = {STATE_SIT, STATE_PAW, STATE_TILT, STATE_BOW, STATE_LOOK, STATE_REVIEW, STATE_TYPE};
  size_t imageBytes = (size_t)pet.surface.size * pet.surface.size * 4;
  BYTE* savedPixels = malloc(imageBytes);
  assert(savedPixels);
  for (unsigned int i = 0; i < sizeof(gestures) / sizeof(gestures[0]); i++) {
    begin_pet_state(&pet, gestures[i]);
    render_pet(&pet);
    int changes = 0;
    while (pet.motion.behavior.ticksRemaining > 1u) {
      int oldPose = pet.renderedGesture, oldUploads = uploads;
      update_pet(&pet);
      int pose = gesture_pose(pet.motion.behavior.state, pet.motion.behavior.elapsedTicks);
      if (pose != oldPose && !changes) memcpy(savedPixels, pet.surface.pixels, imageBytes);
      render_pet(&pet);
      assert(pet.renderedGesture == pose && uploads == oldUploads + (pose != oldPose));
      if (pose != oldPose && !changes && memcmp(savedPixels, pet.surface.pixels, imageBytes)) {
        BYTE* cache = pet.frameCache;
        memcpy(savedPixels, pet.surface.pixels, imageBytes);
        pet.frameCache = NULL; pet.rendered = 0;
        render_pet(&pet);
        assert(memcmp(savedPixels, pet.surface.pixels, imageBytes) == 0);
        pet.frameCache = cache;
        changes++;
      }
    }
    assert(changes);
  }
  free(savedPixels);
  /* Autonomous sleep completes, stretches, then eventually resumes walking. */
  begin_pet_state(&pet, STATE_SLEEP);
  unsigned int sleeping = pet.motion.behavior.ticksRemaining;
  for (unsigned int i = 0; i < sleeping; i++) update_pet(&pet);
  assert(pet.motion.behavior.state == STATE_STRETCH && pet.motion.frame == FRAME_STRETCH);
  int wokeAndWalked = 0;
  for (int i = 0; i < 10000; i++) {
    update_pet(&pet); update_reference_walk(&pet, 50);
    if (pet.motion.behavior.state == STATE_WALK) { wokeAndWalked = 1; break; }
  }
  assert(wokeAndWalked);
  pet.motion.reference = (ReferenceWalk){0}; begin_pet_state(&pet, STATE_WALK);
  /* Fixed per-cat baseline keeps the visible paws within the work area. */
  for (int si = 0; si < 3; si++) {
    int s = g_sizes[si]; g_settings.sizeIndex = si;
    pet.motion.baseY = 2000; clamp_pet_to_work_area(&pet);
    assert(pet.motion.baseY + ground_offset(cat, s) == 1080);
    int originalGround = pet.motion.baseY + ground_offset(cat, s);
    int nextSize = g_sizes[(si + 1) % 3];
    int resizedY = pet.motion.baseY + ground_offset(cat, s) - ground_offset(cat, nextSize);
    assert(resizedY + ground_offset(cat, nextSize) == originalGround);
    assert(ground_offset(cat, 425) == 349);
  }
  /* Select monitor from the intended coordinates, including saved/dragged
     positions, instead of the stale HWND location before first rendering. */
  pet.motion.x = -1700; pet.motion.baseY = 40;
  RECT observedArea; get_work_area(&pet, &observedArea);
  assert(lastMonitorRect.left == -1700 && lastMonitorRect.top == 40);
  assert(lastMonitorRect.right == -1700 + g_sizes[g_settings.sizeIndex]);
  /* Changing speed switches families immediately at the same gait phase. */
  pet.motion.reference.slot = 5; pet.motion.reference.phaseUnits = 150; pet.motion.frame = walk_frames[5];
  ReferenceWalk beforeSpeed = pet.motion.reference;
  g_settings.speedIndex = 2;
  render_pet(&pet); assert(pet.renderedFrame == firstRun + 11);
  int at = pet.motion.x; update_pet(&pet); assert(pet.motion.x == at && pet.motion.frame == walk_frames[5]);
  g_settings.speedIndex = 0; render_pet(&pet);
  assert(pet.renderedFrame == walk_frames[5]);
  assert(memcmp(&pet.motion.reference, &beforeSpeed, sizeof(beforeSpeed)) == 0);
  frozen = uploads + moves;
  pet.visible = 0; pet.motion.frame = 6; render_pet(&pet);
  assert(uploads + moves == frozen);
  destroy_pet_surface(&pet);
  assert(!liveBitmaps && !liveDcs && !screenDcs);
  for (int frame = 0; frame < FRAME_COUNT; frame++) free(g_frames[cat][frame]);
  for (int i = 0; i < (int)RUN_POSES; i++) free(g_runFrames[cat][i]);
  }
  /* Test the actual action-menu dispatcher: both cat menus reach every
     action, preserve the other cat, and reject unrelated menu identifiers. */
  g_settings = (Settings){0}; g_fullscreenHidden = 0;
  memset(g_pets, 0, sizeof(g_pets));
  for (int cat = 0; cat < PET_COUNT; cat++) {
    g_pets[cat].id = cat; g_pets[cat].visible = 1;
    g_pets[cat].motion.x = 100 + cat * 10; g_pets[cat].motion.baseY = g_pets[cat].motion.y = 200;
    pet_behavior_init(&g_pets[cat].motion.behavior, cat + 55, 120);
  }
  const UINT actionMenus[] = {ID_YURI_ACTION_BASE, ID_ONY_ACTION_BASE};
  for (int cat = 0; cat < PET_COUNT; cat++) for (int state = STATE_WALK; state < STATE_COUNT; state++) {
    PetBehavior other = g_pets[1-cat].motion.behavior;
    ReferenceWalk clock = g_pets[cat].motion.reference;
    assert(dispatch_pet_action(actionMenus[cat] + state));
    assert(g_pets[cat].motion.behavior.state == state);
    actionBase = actionMenus[cat]; checkedState = state;
    assert(create_actions_menu(cat, actionBase) && menuItems == STATE_COUNT);
    assert(g_pets[cat].motion.frame == pet_behavior_frame(&g_pets[cat].motion.behavior, clock.slot));
    assert(memcmp(&g_pets[cat].motion.reference, &clock, sizeof(clock)) == 0);
    assert(memcmp(&g_pets[1-cat].motion.behavior, &other, sizeof(other)) == 0);
    assert(g_meeting.cooldown > 0);
  }
  assert(!dispatch_pet_action(ID_PAUSE));
  assert(!dispatch_pet_action(ID_YURI_ACTION_BASE + STATE_COUNT));
  assert(!dispatch_pet_action(ID_ONY_ACTION_BASE + STATE_COUNT));
  /* Meeting restores alert poses/hearts, but a sleeping cat is undisturbed. */
  begin_pet_state(&g_pets[0], STATE_SLEEP); begin_pet_state(&g_pets[1], STATE_WALK);
  g_meeting = (Meeting){0}; update_simulation(SIMULATION_MS);
  assert(g_pets[0].motion.behavior.state == STATE_SLEEP && g_pets[1].motion.behavior.state == STATE_WALK);
  begin_pet_state(&g_pets[0], STATE_WALK);
  update_simulation(SIMULATION_MS);
  for (int cat = 0; cat < PET_COUNT; cat++) {
    assert(g_pets[cat].motion.behavior.state == STATE_ALERT && g_pets[cat].motion.frame == FRAME_ALERT);
    assert(g_pets[cat].motion.loveTicks > 0);
    int x = g_pets[cat].motion.x; update_reference_walk(&g_pets[cat], 250); assert(g_pets[cat].motion.x == x);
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
