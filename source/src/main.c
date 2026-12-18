#include "win32_min.h"
#include "walk_animation.h"
#include "reference_walk.h"
#include "pet_behavior.h"
#include "gesture_animation.h"
#include "run_animation.h"

#define W(x) ((const WCHAR*)L##x)
#define PET_COUNT 2
#define SOURCE_W 425
#define SOURCE_H 425
#define TIMER_ID 1u
#define WM_TRAY (WM_APP + 1u)
#define WM_CAPTURECHANGED 0x0215u
#define WM_CANCELMODE 0x001Fu

typedef struct Pet {
  int id;
  HWND hwnd;
  HDC memdc;
  HBITMAP bitmap;
  HGDIOBJ oldBitmap;
  BYTE* pixels;
  int surfaceSize;
  int x;
  int y;
  BYTE* frameCache;
  int rendered;
  int renderedFrame;
  int renderedGesture;
  int renderedDirection;
  int renderedHearts;
  int renderedX;
  int renderedY;
  int baseY;
  int direction;
  PetBehavior behavior;
  unsigned int behaviorMs;
  int motionFresh;
  int frame;
  int visible;
  int dragging;
  int dragMoved;
  POINT dragCursor;
  int dragWindowX;
  int dragWindowY;
  int dragBaseY;
  int loveTicks;
  ReferenceWalk reference;
} Pet;

static HINSTANCE g_instance;
static HWND g_controller;
static HANDLE g_heap;
static NOTIFYICONDATAW g_tray;
static HICON g_smallIcon;
static int g_trayAdded;
static UINT g_taskbarCreated;
static unsigned int g_trayRetryMs;
static int g_positionsReady;
static Pet g_pets[PET_COUNT];
static int g_fullscreenHidden;
static unsigned long long g_lastUpdateMs;
static unsigned int g_fullscreenCheckMs;
static int g_interactionCooldown;
static unsigned int g_interactionMs;
static UINT g_timerMs;
static const int g_sizes[3] = {176, 224, 288};
static const int g_speeds[3] = {1, 2, 3};
/* Fixed sheet-wide alpha baseline, never adjusted per animation frame. */
static const int g_groundBottom[PET_COUNT] = {349, 349};

static LRESULT MSABI ControllerProc(HWND hwnd, UINT msg, WPARAM wParam, LPARAM lParam);
static LRESULT MSABI PetProc(HWND hwnd, UINT msg, WPARAM wParam, LPARAM lParam);
static void show_context_menu(int x, int y);
static void save_settings(void);
static void update_visibility(void);
static void render_pet(Pet* pet);
static void refresh_timer(void);
static void retry_tray_icon(unsigned int elapsed);

static void mem_zero(void* target, SIZE_T bytes) {
  BYTE* p = (BYTE*)target;
  while (bytes--) *p++ = 0;
}

static void mem_copy(void* target, const void* source, SIZE_T bytes) {
  BYTE* d = (BYTE*)target;
  const BYTE* s = (const BYTE*)source;
  while (bytes--) *d++ = *s++;
}

static int int_abs(int value) { return value < 0 ? -value : value; }
static int int_min(int a, int b) { return a < b ? a : b; }
static int int_max(int a, int b) { return a > b ? a : b; }
static int int_clamp(int value, int low, int high) {
  return value < low ? low : value > high ? high : value;
}

static int ground_offset(int petId, int size) {
  /* Match the exclusive bottom pixel of nearest-neighbor scaled alpha. */
  return (g_groundBottom[petId] * size + SOURCE_H - 1) / SOURCE_H;
}

static UINT wide_len(const WCHAR* text) {
  UINT n = 0;
  if (!text) return 0;
  while (text[n]) n++;
  return n;
}

static void wide_copy(WCHAR* out, const WCHAR* in, UINT capacity) {
  UINT i = 0;
  if (!capacity) return;
  while (i + 1 < capacity && in && in[i]) { out[i] = in[i]; i++; }
  out[i] = 0;
}

static void wide_append(WCHAR* out, const WCHAR* in, UINT capacity) {
  UINT i = wide_len(out);
  UINT j = 0;
  if (!capacity || i >= capacity) return;
  while (i + 1 < capacity && in && in[j]) out[i++] = in[j++];
  out[i] = 0;
}

static void int_to_wide(int value, WCHAR* out, UINT capacity) {
  WCHAR reverse[24];
  UINT n = 0;
  unsigned int number;
  int negative = value < 0;
  if (!capacity) return;
  number = negative ? 0u - (unsigned int)value : (unsigned int)value;
  do { reverse[n++] = (WCHAR)('0' + number % 10u); number /= 10u; } while (number && n < 23u);
  UINT p = 0;
  if (negative && p + 1 < capacity) out[p++] = '-';
  while (n && p + 1 < capacity) out[p++] = reverse[--n];
  out[p] = 0;
}

#include "sprites.h"
#include "settings.h"

static void save_settings(void) {
  /* WM_DESTROY also runs on partial startup. Keep the last good INI then. */
  if (!g_positionsReady) return;
  Settings snapshot = g_settings;
  snapshot.yuriVisible = g_pets[0].visible;
  snapshot.onyankoponVisible = g_pets[1].visible;
  snapshot.yuriX = g_pets[0].x;
  snapshot.yuriY = g_pets[0].baseY;
  snapshot.onyankoponX = g_pets[1].x;
  snapshot.onyankoponY = g_pets[1].baseY;
  store_settings(&snapshot);
}

/* Resize only at a size change. Cache every complete body sprite in
   both directions; no blending, limb deformation or image decoding per tick. */
static void scale_sprite(BYTE* dest, const BYTE* source, int size, int direction) {
  for (int y = 0; y < size; y++) {
    int sy = y * SOURCE_H / size;
    for (int x = 0; x < size; x++) {
      int sx = x * SOURCE_W / size;
      if (direction < 0) sx = SOURCE_W - 1 - sx;
      mem_copy(dest + ((SIZE_T)y * size + x) * 4u,
               source + ((SIZE_T)sy * SOURCE_W + sx) * 4u, 4u);
    }
  }
}

static void create_frame_cache(Pet* pet, int size) {
  SIZE_T frameBytes = (SIZE_T)size * size * 4u;
  int count = CACHED_FRAMES_PER_CAT;
  if (pet->frameCache) CALL(HeapFree)(g_heap, 0, pet->frameCache);
  pet->frameCache = (BYTE*)CALL(HeapAlloc)(g_heap, 0, frameBytes * count * 2u);
  if (!pet->frameCache) return; /* Fall back to scaling the changed frame only. */
  for (int direction = 0; direction < 2; direction++) {
    for (int frame = 0; frame < count; frame++) {
      scale_sprite(pet->frameCache + (direction * count + frame) * frameBytes,
                   frame_pixels(pet->id, frame), size, direction ? -1 : 1);
    }
  }
}

static int create_pet_surface(Pet* pet, int size) {
  HDC screen;
  BITMAPINFO info;
  HBITMAP bitmap;
  void* pixels = NULLPTR;
  if (!pet->memdc) {
    screen = CALL(GetDC)(NULLPTR);
    pet->memdc = CALL(CreateCompatibleDC)(screen);
    CALL(ReleaseDC)(NULLPTR, screen);
    if (!pet->memdc) return 0;
  }
  mem_zero(&info, sizeof(info));
  info.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
  info.bmiHeader.biWidth = size;
  info.bmiHeader.biHeight = -size;
  info.bmiHeader.biPlanes = 1;
  info.bmiHeader.biBitCount = 32;
  info.bmiHeader.biCompression = BI_RGB;
  screen = CALL(GetDC)(NULLPTR);
  bitmap = CALL(CreateDIBSection)(screen, &info, DIB_RGB_COLORS, &pixels, NULLPTR, 0);
  CALL(ReleaseDC)(NULLPTR, screen);
  /* Keep the selected surface and its cache until the replacement is usable. */
  if (!bitmap) return 0;
  HGDIOBJ previous = pixels ? CALL(SelectObject)(pet->memdc, bitmap) : NULLPTR;
  if (!previous) {
    CALL(DeleteObject)(bitmap);
    return 0;
  }
  if (pet->bitmap) CALL(DeleteObject)(pet->bitmap);
  else pet->oldBitmap = previous;
  pet->bitmap = bitmap;
  pet->pixels = (BYTE*)pixels;
  pet->surfaceSize = size;
  pet->rendered = 0;
  create_frame_cache(pet, size);
  return 1;
}

static void destroy_pet_surface(Pet* pet) {
  if (pet->frameCache) CALL(HeapFree)(g_heap, 0, pet->frameCache);
  pet->frameCache = NULLPTR;
  if (pet->memdc && pet->bitmap) {
    CALL(SelectObject)(pet->memdc, pet->oldBitmap);
    CALL(DeleteObject)(pet->bitmap);
  }
  if (pet->memdc) CALL(DeleteDC)(pet->memdc);
  pet->memdc = NULLPTR;
  pet->bitmap = NULLPTR;
  pet->oldBitmap = NULLPTR;
  pet->pixels = NULLPTR;
  pet->surfaceSize = 0;
  pet->rendered = 0;
}

static void blend_pixel(BYTE* pixel, BYTE red, BYTE green, BYTE blue, BYTE alpha) {
  unsigned int inverse = 255u - alpha;
  unsigned int sourceB = (unsigned int)blue * alpha / 255u;
  unsigned int sourceG = (unsigned int)green * alpha / 255u;
  unsigned int sourceR = (unsigned int)red * alpha / 255u;
  pixel[0] = (BYTE)(sourceB + (unsigned int)pixel[0] * inverse / 255u);
  pixel[1] = (BYTE)(sourceG + (unsigned int)pixel[1] * inverse / 255u);
  pixel[2] = (BYTE)(sourceR + (unsigned int)pixel[2] * inverse / 255u);
  pixel[3] = (BYTE)(alpha + (unsigned int)pixel[3] * inverse / 255u);
}

static void draw_heart(Pet* pet, int centerX, int topY, int scale, BYTE red, BYTE green, BYTE blue) {
  static const char shape[][18] = {
    "..####.....####..",
    ".######...######.",
    "########.########",
    "#################",
    "#################",
    ".###############.",
    "..#############..",
    "...###########...",
    "....#########....",
    ".....#######.....",
    "......#####......",
    ".......###.......",
    "........#........"
  };
  int width = (int)sizeof(shape[0]) - 1;
  int height = (int)(sizeof(shape) / sizeof(shape[0]));
  int size = pet->surfaceSize;
  int left = centerX - width * scale / 2;
  for (int y = 0; y < height * scale; y++) {
    int py = topY + y;
    if (py < 0 || py >= size) continue;
    const char* row = shape[y / scale];
    for (int x = 0; x < width * scale; x++) {
      int px = left + x;
      if (px < 0 || px >= size || row[x / scale] != '#') continue;
      blend_pixel(pet->pixels + ((SIZE_T)py * size + px) * 4u, red, green, blue, 232);
    }
  }
}

static void render_pet(Pet* pet) {
  int size, frame, pose, hearts, sameContent;
  POINT destination;
  POINT sourcePoint = {0, 0};
  SIZE windowSize;
  BLENDFUNCTION blend = {AC_SRC_OVER, 0, 255, AC_SRC_ALPHA};
  if (!pet->hwnd || !pet->visible || g_fullscreenHidden) return;
  size = g_sizes[g_settings.sizeIndex];
  if (!pet->pixels || pet->surfaceSize != size) {
    if (!create_pet_surface(pet, size)) return;
  }
  frame = int_clamp(pet->frame, 0, FRAME_COUNT - 1);
  if (uses_run_gait(pet->behavior.state, g_settings.speedIndex)) {
    frame = FRAME_COUNT + run_pose(&pet->reference);
  }
  destination.x = pet->x;
  destination.y = pet->y;
  pose = gesture_pose(pet->behavior.state, pet->behavior.elapsedTicks);
  hearts = pet->loveTicks > 0 ? 1 : 0;
  sameContent = pet->rendered && pet->renderedFrame == frame &&
                pet->renderedGesture == pose &&
                pet->renderedDirection == pet->direction && pet->renderedHearts == hearts;
  if (sameContent) {
    if (pet->renderedX == destination.x && pet->renderedY == destination.y) return;
    /* Microsoft documents NULL source, size, blend and zero flags for a
       position-only update; reuse the compositor's existing pixels. */
    if (CALL(UpdateLayeredWindow)(pet->hwnd, NULLPTR, &destination, NULLPTR,
                                 NULLPTR, NULLPTR, 0, NULLPTR, 0)) {
      pet->renderedX = destination.x;
      pet->renderedY = destination.y;
    } else pet->rendered = 0;
    return;
  }
  if (pose) {
    gesture_render(pet->pixels, frame_pixels(pet->id, frame), size,
                   pet->direction, pet->id, pose);
  } else if (pet->frameCache) {
    SIZE_T frameBytes = (SIZE_T)size * size * 4u;
    int index = frame + (pet->direction < 0 ? CACHED_FRAMES_PER_CAT : 0);
    mem_copy(pet->pixels, pet->frameCache + index * frameBytes, frameBytes);
  } else {
    scale_sprite(pet->pixels, frame_pixels(pet->id, frame), size, pet->direction);
  }
  if (hearts) {
    int scale = size >= 270 ? 2 : 1;
    draw_heart(pet, size / 2, 8, scale, 255, 92, 156);
  }
  windowSize.cx = windowSize.cy = size;
  pet->rendered = CALL(UpdateLayeredWindow)(pet->hwnd, NULLPTR, &destination, &windowSize,
                                           pet->memdc, &sourcePoint, 0, &blend, ULW_ALPHA) != 0;
  if (pet->rendered) {
    pet->renderedFrame = frame;
    pet->renderedGesture = pose;
    pet->renderedDirection = pet->direction;
    pet->renderedHearts = hearts;
    pet->renderedX = destination.x;
    pet->renderedY = destination.y;
  }
}

static void get_work_area(Pet* pet, RECT* area) {
  MONITORINFO info;
  HMONITOR monitor;
  if (pet) {
    int size = g_sizes[g_settings.sizeIndex];
    RECT bounds = {pet->x, pet->baseY, pet->x + size, pet->baseY + ground_offset(pet->id, size)};
    monitor = CALL(MonitorFromRect)(&bounds, MONITOR_DEFAULTTONEAREST);
  } else monitor = CALL(MonitorFromWindow)(g_controller, MONITOR_DEFAULTTONEAREST);
  mem_zero(&info, sizeof(info));
  info.cbSize = sizeof(info);
  if (monitor && CALL(GetMonitorInfoW)(monitor, &info)) {
    *area = info.rcWork;
    return;
  }
  area->left = CALL(GetSystemMetrics)(SM_XVIRTUALSCREEN);
  area->top = CALL(GetSystemMetrics)(SM_YVIRTUALSCREEN);
  area->right = area->left + CALL(GetSystemMetrics)(SM_CXVIRTUALSCREEN);
  area->bottom = area->top + CALL(GetSystemMetrics)(SM_CYVIRTUALSCREEN);
}

static void clamp_pet_to_work_area(Pet* pet) {
  RECT area;
  int size = g_sizes[g_settings.sizeIndex];
  get_work_area(pet, &area);
  if (area.left >= area.right || area.top >= area.bottom) return;
  pet->x = int_clamp(pet->x, area.left, int_max(area.left, area.right - size));
  pet->baseY = int_clamp(pet->baseY, area.top, int_max(area.top, area.bottom - ground_offset(pet->id, size)));
  if (!pet->dragging) pet->y = pet->baseY - pet_behavior_jump_offset(&pet->behavior, size);
}

/* A paused or resting pet may never enter the walker's bounds check. Windows
   may have moved the HWND independently, invalidating its cached position. */
static void refresh_work_areas(void) {
  if (!g_positionsReady) return;
  for (int i = 0; i < PET_COUNT; i++) {
    Pet* pet = &g_pets[i];
    if (pet->dragging) continue; /* end_drag uses the final cursor position. */
    clamp_pet_to_work_area(pet);
    pet->rendered = 0;
    render_pet(pet);
  }
}

static int is_saved_position_valid(int x, int y) {
  int vx = CALL(GetSystemMetrics)(SM_XVIRTUALSCREEN);
  int vy = CALL(GetSystemMetrics)(SM_YVIRTUALSCREEN);
  int vw = CALL(GetSystemMetrics)(SM_CXVIRTUALSCREEN);
  int vh = CALL(GetSystemMetrics)(SM_CYVIRTUALSCREEN);
  return x > vx - 500 && x < vx + vw + 500 && y > vy - 500 && y < vy + vh + 500;
}

static void reset_pet_positions(void) {
  RECT area;
  int size = g_sizes[g_settings.sizeIndex];
  get_work_area(&g_pets[0], &area);
  g_pets[0].x = area.left + int_min(70, int_max(0, (area.right - area.left - size) / 5));
  g_pets[1].x = area.right - size - int_min(70, int_max(0, (area.right - area.left - size) / 5));
  for (int i = 0; i < PET_COUNT; i++) {
    g_pets[i].x = int_clamp(g_pets[i].x, area.left, int_max(area.left, area.right - size));
    g_pets[i].baseY = int_max(area.top, area.bottom - ground_offset(i, size));
    g_pets[i].y = g_pets[i].baseY;
  }
  g_pets[0].direction = 1;
  g_pets[1].direction = -1;
}

static void init_pet_positions(void) {
  int size = g_sizes[g_settings.sizeIndex];
  RECT area;
  get_work_area(&g_pets[0], &area);
  if (is_saved_position_valid(g_settings.yuriX, g_settings.yuriY)) {
    g_pets[0].x = g_settings.yuriX;
    g_pets[0].baseY = g_settings.yuriY;
  } else {
    g_pets[0].x = area.left + 70;
    g_pets[0].baseY = area.bottom - ground_offset(0, size);
  }
  if (is_saved_position_valid(g_settings.onyankoponX, g_settings.onyankoponY)) {
    g_pets[1].x = g_settings.onyankoponX;
    g_pets[1].baseY = g_settings.onyankoponY;
  } else {
    g_pets[1].x = area.right - size - 70;
    g_pets[1].baseY = area.bottom - ground_offset(1, size);
  }
  for (int i = 0; i < PET_COUNT; i++) clamp_pet_to_work_area(&g_pets[i]);
  g_positionsReady = 1;
}

static int foreground_is_fullscreen(void) {
  HWND foreground = CALL(GetForegroundWindow)();
  RECT windowRect;
  MONITORINFO monitorInfo;
  HMONITOR monitor;
  if (!foreground || foreground == g_controller || foreground == g_pets[0].hwnd ||
      foreground == g_pets[1].hwnd || foreground == CALL(GetShellWindow)() ||
      foreground == CALL(GetDesktopWindow)() || !CALL(IsWindowVisible)(foreground)) return 0;
  if (!CALL(GetWindowRect)(foreground, &windowRect)) return 0;
  monitor = CALL(MonitorFromWindow)(foreground, MONITOR_DEFAULTTONEAREST);
  mem_zero(&monitorInfo, sizeof(monitorInfo));
  monitorInfo.cbSize = sizeof(monitorInfo);
  if (!monitor || !CALL(GetMonitorInfoW)(monitor, &monitorInfo)) return 0;
  return windowRect.left <= monitorInfo.rcMonitor.left + 2 &&
         windowRect.top <= monitorInfo.rcMonitor.top + 2 &&
         windowRect.right >= monitorInfo.rcMonitor.right - 2 &&
         windowRect.bottom >= monitorInfo.rcMonitor.bottom - 2;
}

static void update_visibility(void) {
  for (int i = 0; i < PET_COUNT; i++) {
    if (!g_pets[i].hwnd) continue;
    LONG_PTR exStyle = CALL(GetWindowLongPtrW)(g_pets[i].hwnd, GWL_EXSTYLE);
    LONG_PTR targetStyle = g_settings.clickThrough ? exStyle | WS_EX_TRANSPARENT : exStyle & ~((LONG_PTR)WS_EX_TRANSPARENT);
    if (targetStyle != exStyle) CALL(SetWindowLongPtrW)(g_pets[i].hwnd, GWL_EXSTYLE, targetStyle);
    if (g_pets[i].visible && !g_fullscreenHidden) {
      CALL(ShowWindow)(g_pets[i].hwnd, SW_SHOWNOACTIVATE);
      CALL(SetWindowPos)(g_pets[i].hwnd, HWND_TOPMOST, g_pets[i].x, g_pets[i].y,
                         g_sizes[g_settings.sizeIndex], g_sizes[g_settings.sizeIndex],
                         SWP_NOACTIVATE | SWP_SHOWWINDOW);
      render_pet(&g_pets[i]);
    } else {
      CALL(ShowWindow)(g_pets[i].hwnd, SW_HIDE);
    }
  }
  refresh_timer();
}

#include "simulation.h"

/* Account for the interval under the old visibility state. Fullscreen polling
   must keep running even while both cats' clocks are frozen. */
static void update_all(void) {
  unsigned long long now = CALL(GetTickCount64)();
  unsigned long long elapsed = now - g_lastUpdateMs;
  g_lastUpdateMs = now;
  if (elapsed > 250u) elapsed = 250u;
  retry_tray_icon((unsigned int)elapsed);
  update_simulation((unsigned int)elapsed);
  for (int i = 0; i < PET_COUNT; i++) update_reference_walk(&g_pets[i], (unsigned int)elapsed);
  g_fullscreenCheckMs += (unsigned int)elapsed;
  if (g_fullscreenCheckMs >= 500u) {
    g_fullscreenCheckMs -= 500u;
    int hidden = g_settings.autoHideFullscreen && foreground_is_fullscreen();
    if (hidden != g_fullscreenHidden) {
      g_fullscreenHidden = hidden;
      update_visibility();
      return;
    }
  }
  for (int i = 0; i < PET_COUNT; i++) render_pet(&g_pets[i]);
  refresh_timer();
}

static int is_autostart_enabled(void) {
  HKEY key = NULLPTR;
  DWORD size = 0;
  DWORD type = 0;
  LONG result = CALL(RegCreateKeyExW)(HKEY_CURRENT_USER,
    W("Software\\Microsoft\\Windows\\CurrentVersion\\Run"), 0, NULLPTR, 0,
    KEY_QUERY_VALUE, NULLPTR, &key, NULLPTR);
  if (result != ERROR_SUCCESS || !key) return 0;
  result = CALL(RegQueryValueExW)(key, W("mknkDesktopCats"), NULLPTR, &type, NULLPTR, &size);
  CALL(RegCloseKey)(key);
  return result == ERROR_SUCCESS && type == REG_SZ && size > 2u;
}

static int set_autostart(int enabled) {
  HKEY key = NULLPTR;
  DWORD disposition = 0;
  LONG result = CALL(RegCreateKeyExW)(HKEY_CURRENT_USER,
    W("Software\\Microsoft\\Windows\\CurrentVersion\\Run"), 0, NULLPTR, 0,
    KEY_SET_VALUE | KEY_QUERY_VALUE, NULLPTR, &key, &disposition);
  if (result != ERROR_SUCCESS || !key) return 0;
  if (enabled) {
    WCHAR executable[900];
    WCHAR command[920];
    DWORD length = CALL(GetModuleFileNameW)(NULLPTR, executable, 895u);
    if (!length || length >= 895u) { CALL(RegCloseKey)(key); return 0; }
    command[0] = '"'; command[1] = 0;
    wide_append(command, executable, 920u);
    wide_append(command, W("\""), 920u);
    result = CALL(RegSetValueExW)(key, W("mknkDesktopCats"), 0, REG_SZ,
      (const BYTE*)command, (wide_len(command) + 1u) * 2u);
  } else {
    result = CALL(RegDeleteValueW)(key, W("mknkDesktopCats"));
    if (result == 2) result = ERROR_SUCCESS;
  }
  CALL(RegCloseKey)(key);
  return result == ERROR_SUCCESS;
}

enum MenuIds {
  ID_YURI_VISIBLE = 1001,
  ID_ONY_VISIBLE,
  ID_PAUSE,
  ID_CLICK_THROUGH,
  ID_SIZE_SMALL,
  ID_SIZE_NORMAL,
  ID_SIZE_LARGE,
  ID_SPEED_SLOW,
  ID_SPEED_NORMAL,
  ID_SPEED_FAST,
  ID_AUTOSTART,
  ID_AUTOHIDE,
  ID_RESET_POSITIONS,
  ID_EXIT,
  ID_YURI_ACTION_BASE = 1100,
  ID_ONY_ACTION_BASE = 1120
};
#include "version_ui.h"

static void apply_pet_action(int petId, int state) {
  if (petId < 0 || petId >= PET_COUNT) return;
  begin_pet_state(&g_pets[petId], state);
  /* handle_menu already charged the preceding interval to the old action. */
  g_pets[petId].motionFresh = 0;
  g_interactionCooldown = 600;
}

static int dispatch_pet_action(UINT id) {
  if (id >= ID_YURI_ACTION_BASE && id < ID_YURI_ACTION_BASE + STATE_COUNT) {
    apply_pet_action(0, (int)id - ID_YURI_ACTION_BASE);
    return 1;
  }
  if (id >= ID_ONY_ACTION_BASE && id < ID_ONY_ACTION_BASE + STATE_COUNT) {
    apply_pet_action(1, (int)id - ID_ONY_ACTION_BASE);
    return 1;
  }
  return 0;
}

static void append_checked_item(HMENU menu, UINT id, const WCHAR* label, int checked) {
  CALL(AppendMenuW)(menu, MF_STRING | (checked ? MF_CHECKED : 0u), id, label);
}

static void append_submenu(HMENU menu, HMENU child, const WCHAR* label) {
  if (child && !CALL(AppendMenuW)(menu, MF_POPUP, (UINT_PTR)child, label))
    CALL(DestroyMenu)(child);
}

static HMENU create_actions_menu(int petId, UINT base) {
  static const WCHAR* const labels[STATE_COUNT] = {
    [STATE_WALK] = W("歩く"), [STATE_SIT] = W("座る（まばたき）"),
    [STATE_SLEEP] = W("眠る"), [STATE_STRETCH] = W("伸びをする"),
    [STATE_PAW] = W("前足を振る"), [STATE_JUMP] = W("ジャンプする"),
    [STATE_ALERT] = W("こちらを見る"), [STATE_RUN] = W("走る"),
    [STATE_TILT] = W("首をかしげる"), [STATE_BOW] = W("しょんぼりする"),
    [STATE_LOOK] = W("あたりを見回す"), [STATE_REVIEW] = W("手元を確かめる"),
    [STATE_TYPE] = W("パソコンを打つ")
  };
  HMENU menu = CALL(CreatePopupMenu)();
  if (!menu) return menu;
  for (int state = STATE_WALK; state < STATE_COUNT; state++)
    append_checked_item(menu, base + state, labels[state], g_pets[petId].behavior.state == state);
  return menu;
}

static void show_context_menu(int x, int y) {
  HMENU menu = CALL(CreatePopupMenu)();
  HMENU sizes = CALL(CreatePopupMenu)();
  HMENU speeds = CALL(CreatePopupMenu)();
  if (!menu || !sizes || !speeds) {
    if (menu) CALL(DestroyMenu)(menu);
    if (sizes) CALL(DestroyMenu)(sizes);
    if (speeds) CALL(DestroyMenu)(speeds);
    return;
  }
  CALL(AppendMenuW)(menu, MF_STRING | 0x0001u, 0, (const WCHAR*)APP_TITLE_VERSION_W);
  CALL(AppendMenuW)(menu, MF_STRING | 0x0001u, 0, W("ネコシステム社・歩行とくつろぎ"));
  CALL(AppendMenuW)(menu, MF_SEPARATOR, 0, NULLPTR);
  append_checked_item(menu, ID_YURI_VISIBLE, W("ゆりちゃんを表示"), g_pets[0].visible);
  append_checked_item(menu, ID_ONY_VISIBLE, W("オニャンコポンを表示"), g_pets[1].visible);
  append_checked_item(menu, ID_PAUSE, W("動きを一時停止"), g_settings.paused);
  append_checked_item(menu, ID_CLICK_THROUGH, W("クリックをすり抜ける"), g_settings.clickThrough);

  HMENU yuriActions = create_actions_menu(0, ID_YURI_ACTION_BASE);
  HMENU onyActions = create_actions_menu(1, ID_ONY_ACTION_BASE);
  append_submenu(menu, yuriActions, W("ゆりちゃんの動作"));
  append_submenu(menu, onyActions, W("オニャンコポンの動作"));

  append_checked_item(sizes, ID_SIZE_SMALL, W("小さめ"), g_settings.sizeIndex == 0);
  append_checked_item(sizes, ID_SIZE_NORMAL, W("ふつう"), g_settings.sizeIndex == 1);
  append_checked_item(sizes, ID_SIZE_LARGE, W("大きめ"), g_settings.sizeIndex == 2);
  append_submenu(menu, sizes, W("大きさ"));

  append_checked_item(speeds, ID_SPEED_SLOW, W("ゆっくり"), g_settings.speedIndex == 0);
  append_checked_item(speeds, ID_SPEED_NORMAL, W("ふつう"), g_settings.speedIndex == 1);
  append_checked_item(speeds, ID_SPEED_FAST, W("元気"), g_settings.speedIndex == 2);
  append_submenu(menu, speeds, W("動く速さ"));

  CALL(AppendMenuW)(menu, MF_SEPARATOR, 0, NULLPTR);
  append_checked_item(menu, ID_AUTOSTART, W("Windowsと同時に起動"), is_autostart_enabled());
  append_checked_item(menu, ID_AUTOHIDE, W("全画面中は隠す"), g_settings.autoHideFullscreen);
  CALL(AppendMenuW)(menu, MF_STRING, ID_RESET_POSITIONS, W("2匹を呼び戻す"));
  CALL(AppendMenuW)(menu, MF_SEPARATOR, 0, NULLPTR);
  CALL(AppendMenuW)(menu, MF_STRING, ID_VERSION_INFO, W("バージョン情報…"));
  CALL(AppendMenuW)(menu, MF_STRING, ID_EXIT, W("終了"));
  CALL(SetForegroundWindow)(g_controller);
  CALL(TrackPopupMenu)(menu, TPM_RIGHTBUTTON, x, y, 0, g_controller, NULLPTR);
  CALL(PostMessageW)(g_controller, WM_NULL, 0, 0);
  CALL(DestroyMenu)(menu);
}

static void change_size(int newIndex) {
  int oldSize = g_sizes[g_settings.sizeIndex];
  int newSize;
  newIndex = int_clamp(newIndex, 0, 2);
  if (newIndex == g_settings.sizeIndex) return;
  newSize = g_sizes[newIndex];
  g_settings.sizeIndex = newIndex;
  for (int i = 0; i < PET_COUNT; i++) {
    g_pets[i].x += (oldSize - newSize) / 2;
    g_pets[i].baseY += ground_offset(i, oldSize) - ground_offset(i, newSize);
    g_pets[i].y = g_pets[i].baseY;
    clamp_pet_to_work_area(&g_pets[i]);
  }
}

static void handle_menu(UINT id) {
  if (handle_version_info(id)) return;
  /* Settle elapsed time under the old visibility/pause state before a user
     action. A coarse idle timer must not replay time spent paused or hidden. */
  update_all();
  if (dispatch_pet_action(id)) {
    update_visibility();
    return;
  }
  switch (id) {
    case ID_YURI_VISIBLE:
      g_pets[0].visible = !g_pets[0].visible;
      break;
    case ID_ONY_VISIBLE:
      g_pets[1].visible = !g_pets[1].visible;
      break;
    case ID_PAUSE:
      g_settings.paused = !g_settings.paused;
      break;
    case ID_CLICK_THROUGH:
      g_settings.clickThrough = !g_settings.clickThrough;
      break;
    case ID_SIZE_SMALL: change_size(0); break;
    case ID_SIZE_NORMAL: change_size(1); break;
    case ID_SIZE_LARGE: change_size(2); break;
    case ID_SPEED_SLOW: g_settings.speedIndex = 0; break;
    case ID_SPEED_NORMAL: g_settings.speedIndex = 1; break;
    case ID_SPEED_FAST: g_settings.speedIndex = 2; break;
    case ID_AUTOSTART:
      if (!set_autostart(!is_autostart_enabled()))
        show_app_message(NULLPTR, W("自動起動の設定を変更できませんでした。"), W("mknkDesktopCats"));
      break;
    case ID_AUTOHIDE:
      g_settings.autoHideFullscreen = !g_settings.autoHideFullscreen;
      if (!g_settings.autoHideFullscreen && g_fullscreenHidden) {
        g_fullscreenHidden = 0;
      }
      break;
    case ID_RESET_POSITIONS:
      g_pets[0].visible = g_pets[1].visible = 1;
      reset_pet_positions();
      break;
    case ID_EXIT:
      CALL(DestroyWindow)(g_controller);
      return;
    default: return;
  }
  update_visibility();
  save_settings();
}

static void add_tray_icon(void) {
  g_trayRetryMs = 0;
  mem_zero(&g_tray, sizeof(g_tray));
  g_tray.cbSize = sizeof(g_tray);
  g_tray.hWnd = g_controller;
  g_tray.uID = 1;
  g_tray.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
  g_tray.uCallbackMessage = WM_TRAY;
  g_tray.hIcon = g_smallIcon ? g_smallIcon : CALL(LoadIconW)(g_instance, APP_ICON_RESOURCE);
  wide_copy(g_tray.szTip, (const WCHAR*)APP_TITLE_VERSION_W, 128u);
  g_trayAdded = CALL(Shell_NotifyIconW)(NIM_ADD, &g_tray) != 0;
}

/* Explorer may still be starting at login. Hidden or click-through pets
   depend on the tray menu for recovery. */
static void retry_tray_icon(unsigned int elapsed) {
  if (!g_controller || g_trayAdded) return;
  g_trayRetryMs += elapsed;
  if (g_trayRetryMs >= 5000u) add_tray_icon();
}

static void remove_tray_icon(void) {
  if (g_trayAdded) CALL(Shell_NotifyIconW)(NIM_DELETE, &g_tray);
  g_trayAdded = 0;
}

static void show_menu_at_cursor(void) {
  POINT cursor;
  if (CALL(GetCursorPos)(&cursor)) show_context_menu(cursor.x, cursor.y);
}

/* Use the coordinates carried by the event. The pointer may already have
   moved again when a queued button-up reaches us. */
static int mouse_position(HWND hwnd, LPARAM coords, POINT* screen) {
  screen->x = GET_X_LPARAM(coords);
  screen->y = GET_Y_LPARAM(coords);
  return CALL(ClientToScreen)(hwnd, screen);
}

static void begin_drag(Pet* pet, HWND hwnd, LPARAM coords) {
  POINT cursor;
  if (pet->dragging || !mouse_position(hwnd, coords, &cursor)) return;
  update_all();
  if (!pet->visible || g_fullscreenHidden || g_settings.clickThrough) return;
  CALL(SetCapture)(hwnd);
  if (CALL(GetCapture)() != hwnd) return;
  pet->dragCursor = cursor;
  pet->dragWindowX = pet->x;
  pet->dragWindowY = pet->y;
  pet->dragBaseY = pet->baseY;
  pet->dragMoved = 0;
  pet->dragging = 1;
  refresh_timer();
}

static void move_drag(Pet* pet, POINT cursor) {
  int dx = cursor.x - pet->dragCursor.x;
  int dy = cursor.y - pet->dragCursor.y;
  if (!pet->dragMoved && int_abs(dx) <= 2 && int_abs(dy) <= 2) return;
  pet->dragMoved = 1;
  pet->x = pet->dragWindowX + dx;
  pet->y = pet->dragWindowY + dy;
  pet->baseY = pet->dragBaseY + dy;
}

static void end_drag(Pet* pet, UINT message) {
  if (!pet->dragging) return;
  update_all();
  if (!pet->dragging) return; /* A visibility change can revoke capture. */
  /* ReleaseCapture can synchronously deliver WM_CAPTURECHANGED. */
  pet->dragging = 0;
  if (message != WM_CAPTURECHANGED) CALL(ReleaseCapture)();
  clamp_pet_to_work_area(pet);
  if (message == WM_LBUTTONUP && !pet->dragMoved && !g_settings.paused) {
    pet->loveTicks = 70;
    begin_pet_state(pet, STATE_PAW);
  }
  save_settings();
  render_pet(pet);
  refresh_timer();
}

static LRESULT MSABI PetProc(HWND hwnd, UINT msg, WPARAM wParam, LPARAM lParam) {
  Pet* pet = (Pet*)(LONG_PTR)CALL(GetWindowLongPtrW)(hwnd, GWLP_USERDATA);
  (void)wParam;
  if (msg == WM_NCCREATE) {
    CREATESTRUCTW* create = (CREATESTRUCTW*)(LONG_PTR)lParam;
    pet = (Pet*)create->lpCreateParams;
    CALL(SetWindowLongPtrW)(hwnd, GWLP_USERDATA, (LONG_PTR)pet);
    pet->hwnd = hwnd;
    return CALL(DefWindowProcW)(hwnd, msg, wParam, lParam);
  }
  if (!pet) return CALL(DefWindowProcW)(hwnd, msg, wParam, lParam);

  switch (msg) {
    case WM_NCHITTEST: {
      RECT rect;
      int px, py, size;
      if (g_settings.clickThrough) return HTTRANSPARENT;
      if (!pet->pixels || !CALL(GetWindowRect)(hwnd, &rect)) return HTCLIENT;
      px = GET_X_LPARAM(lParam) - rect.left;
      py = GET_Y_LPARAM(lParam) - rect.top;
      size = pet->surfaceSize;
      if (px < 0 || py < 0 || px >= size || py >= size) return HTTRANSPARENT;
      return pet->pixels[((SIZE_T)py * size + px) * 4u + 3] < 20 ? HTTRANSPARENT : HTCLIENT;
    }
    case WM_LBUTTONDOWN:
      begin_drag(pet, hwnd, lParam);
      return 0;
    case WM_MOUSEMOVE:
    case WM_LBUTTONUP: {
      if (!pet->dragging) return 0;
      POINT cursor;
      if (mouse_position(hwnd, lParam, &cursor)) move_drag(pet, cursor);
      else if (msg == WM_LBUTTONUP) msg = WM_CANCELMODE;
      if (msg == WM_MOUSEMOVE) render_pet(pet);
      else end_drag(pet, msg);
      return 0;
    }
    case WM_CAPTURECHANGED:
    case WM_CANCELMODE:
      end_drag(pet, msg);
      return 0;
    case WM_LBUTTONDBLCLK:
      update_all();
      if (!g_settings.paused) {
        pet->loveTicks = 90;
        begin_pet_state(pet, STATE_JUMP);
        render_pet(pet);
        refresh_timer();
      }
      return 0;
    case WM_RBUTTONUP:
      show_menu_at_cursor();
      return 0;
    case WM_CLOSE:
      update_all();
      pet->visible = 0;
      update_visibility();
      save_settings();
      return 0;
    default:
      return CALL(DefWindowProcW)(hwnd, msg, wParam, lParam);
  }
}

static LRESULT MSABI ControllerProc(HWND hwnd, UINT msg, WPARAM wParam, LPARAM lParam) {
  if (g_taskbarCreated && msg == g_taskbarCreated && g_positionsReady) {
    add_tray_icon();
    return 0;
  }
  switch (msg) {
    case WM_CREATE:
      if (!CALL(SetTimer)(hwnd, TIMER_ID, TIMER_MS, NULLPTR)) return -1;
      g_timerMs = TIMER_MS;
      return 0;
    case WM_TIMER:
      if (g_positionsReady && (UINT_PTR)wParam == TIMER_ID) update_all();
      return 0;
    case WM_SETTINGCHANGE:
      if (wParam != SPI_SETWORKAREA) return CALL(DefWindowProcW)(hwnd, msg, wParam, lParam);
      /* fall through */
    case WM_DISPLAYCHANGE:
      refresh_work_areas();
      return 0;
    case WM_COMMAND:
      handle_menu(LOWORD(wParam));
      return 0;
    case WM_TRAY: {
      UINT event = (UINT)lParam;
      if (event == WM_RBUTTONUP || event == WM_CONTEXTMENU) {
        show_menu_at_cursor();
      } else if (event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK) {
        update_all();
        if (!g_pets[0].visible && !g_pets[1].visible) g_pets[0].visible = g_pets[1].visible = 1;
        g_pets[0].loveTicks = g_pets[1].loveTicks = 80;
        update_visibility();
        save_settings();
      }
      return 0;
    }
    case WM_QUERYENDSESSION:
      save_settings();
      return TRUE;
    case WM_CLOSE:
      CALL(DestroyWindow)(hwnd);
      return 0;
    case WM_DESTROY:
      CALL(KillTimer)(hwnd, TIMER_ID);
      remove_tray_icon();
      save_settings();
      g_positionsReady = 0;
      for (int i = 0; i < PET_COUNT; i++) {
        if (g_pets[i].hwnd) {
          HWND petWindow = g_pets[i].hwnd;
          g_pets[i].hwnd = NULLPTR;
          CALL(DestroyWindow)(petWindow);
        }
      }
      CALL(PostQuitMessage)(0);
      return 0;
    default:
      return CALL(DefWindowProcW)(hwnd, msg, wParam, lParam);
  }
}

static int register_window_classes(void) {
  WNDCLASSEXW windowClass;
  g_smallIcon = CALL(LoadImageW)(g_instance, APP_ICON_RESOURCE, IMAGE_ICON,
    CALL(GetSystemMetrics)(SM_CXSMICON), CALL(GetSystemMetrics)(SM_CYSMICON), 0);
  mem_zero(&windowClass, sizeof(windowClass));
  windowClass.cbSize = sizeof(windowClass);
  windowClass.style = CS_DBLCLKS;
  windowClass.lpfnWndProc = PetProc;
  windowClass.hInstance = g_instance;
  windowClass.hIcon = CALL(LoadIconW)(g_instance, APP_ICON_RESOURCE);
  windowClass.hIconSm = g_smallIcon;
  windowClass.hCursor = CALL(LoadCursorW)(NULLPTR, IDC_ARROW);
  windowClass.lpszClassName = W("mknkDesktopCats.Pet");
  if (!CALL(RegisterClassExW)(&windowClass)) return 0;

  windowClass.style = 0;
  windowClass.lpfnWndProc = ControllerProc;
  windowClass.lpszClassName = W("mknkDesktopCats.Controller");
  return CALL(RegisterClassExW)(&windowClass) != 0;
}

#ifndef MKNK_UNIT_TEST
__attribute__((noreturn)) void MSABI WinMainCRTStartup(void) {
  MSG message;
  int result;
  g_heap = CALL(GetProcessHeap)();
  g_instance = CALL(GetModuleHandleW)(NULLPTR);
  CALL(SetProcessDPIAware)();
  HANDLE singleInstance = CALL(CreateMutexW)(NULLPTR, FALSE, W("Local\\mknkDesktopCats.Singleton"));
  if (!singleInstance) {
    show_app_message(NULLPTR, W("起動状態を確認できませんでした。"), W("mknkDesktopCats"));
    CALL(ExitProcess)(1);
  }
  if (CALL(GetLastError)() == ERROR_ALREADY_EXISTS) {
    show_app_message(NULLPTR, W("ゆりちゃんとオニャンコポンは、すでにデスクトップにいます。"), W("mknkDesktopCats"));
    CALL(CloseHandle)(singleInstance);
    CALL(ExitProcess)(0);
  }

  init_settings_path();
  load_settings();
  if (!init_sprites()) {
    show_app_message(NULLPTR, W("内蔵されている猫の画像を読み込めませんでした。"), W("mknkDesktopCats"));
    CALL(ExitProcess)(2);
  }
  if (!register_window_classes()) {
    show_app_message(NULLPTR, W("ウィンドウの初期化に失敗しました。"), W("mknkDesktopCats"));
    free_sprites();
    CALL(ExitProcess)(3);
  }

  g_controller = CALL(CreateWindowExW)(0, W("mknkDesktopCats.Controller"), W("mknkDesktopCats"),
    WS_POPUP, 0, 0, 1, 1, NULLPTR, NULLPTR, g_instance, NULLPTR);
  if (!g_controller) {
    free_sprites();
    CALL(ExitProcess)(4);
  }

  WCHAR reviewMode[2];
  int reviewWindows = CALL(GetEnvironmentVariableW)(W("MKNK_DESKTOP_REVIEW"), reviewMode, 2) == 1u &&
                      reviewMode[0] == (WCHAR)'1';
  for (int i = 0; i < PET_COUNT; i++) {
    Pet* pet = &g_pets[i];
    pet->id = i;
    pet->visible = i == 0 ? g_settings.yuriVisible : g_settings.onyankoponVisible;
    pet->direction = i == 0 ? 1 : -1;
    pet_behavior_init(&pet->behavior, (unsigned int)CALL(GetTickCount64)() + (unsigned int)i * 2654435761u,
                      120u + (unsigned int)i * 50u);
    pet->frame = 0;
    if (reviewWindows) pet->behavior.ticksRemaining = 0x7fffffffu;
    // Review mode exposes the real layered windows to desktop capture tools.
    DWORD windowStyle = WS_EX_LAYERED | WS_EX_TOPMOST;
    if (!reviewWindows) windowStyle |= WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    pet->hwnd = CALL(CreateWindowExW)(windowStyle,
      W("mknkDesktopCats.Pet"), i == 0 ? W("ゆりちゃん") : W("オニャンコポン"), WS_POPUP,
      0, 0, g_sizes[g_settings.sizeIndex], g_sizes[g_settings.sizeIndex],
      NULLPTR, NULLPTR, g_instance, pet);
    if (!pet->hwnd || !create_pet_surface(pet, g_sizes[g_settings.sizeIndex])) {
      show_app_message(NULLPTR, W("猫の表示ウィンドウを作成できませんでした。"), W("mknkDesktopCats"));
      CALL(DestroyWindow)(g_controller);
      break;
    }
  }

  int started = g_pets[0].hwnd && g_pets[1].hwnd;
  if (started) {
    init_pet_positions();
    g_taskbarCreated = CALL(RegisterWindowMessageW)(W("TaskbarCreated"));
    add_tray_icon();
    update_visibility();
    g_lastUpdateMs = CALL(GetTickCount64)();
  }

  while ((result = CALL(GetMessageW)(&message, NULLPTR, 0, 0)) > 0) {
    CALL(TranslateMessage)(&message);
    CALL(DispatchMessageW)(&message);
  }

  for (int i = 0; i < PET_COUNT; i++) destroy_pet_surface(&g_pets[i]);
  free_sprites();
  if (g_smallIcon) CALL(DestroyIcon)(g_smallIcon);
  CALL(CloseHandle)(singleInstance);
  CALL(ExitProcess)(!started ? 6u : result < 0 ? 5u : 0u);
  for (;;) { }
}
#endif
