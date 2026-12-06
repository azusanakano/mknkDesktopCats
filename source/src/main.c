#include "win32_min.h"
#include "walk_animation.h"
#include "reference_walk.h"
#include "pet_behavior.h"
#include "gesture_animation.h"
#include "onyankopon_walk.h"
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
  int previousX;
  int previousY;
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

typedef struct Settings {
  int yuriVisible;
  int onyankoponVisible;
  int paused;
  int clickThrough;
  int autoHideFullscreen;
  int sizeIndex;
  int speedIndex;
  int yuriX;
  int yuriY;
  int onyankoponX;
  int onyankoponY;
} Settings;

extern const BYTE _binary_sprites_rle_start[];
extern const BYTE _binary_sprites_rle_end[];

static HINSTANCE g_instance;
static HWND g_controller;
static HANDLE g_singleInstance;
static HANDLE g_heap;
static NOTIFYICONDATAW g_tray;
static int g_trayAdded;
static Settings g_settings;
static WCHAR g_settingsPath[640];
static Pet g_pets[PET_COUNT];
static BYTE* g_spriteMemory;
static BYTE* g_frames[PET_COUNT][FRAME_COUNT];
static BYTE* g_onyankoponExtra[ONYANKOPON_EXTRA_POSES];
static BYTE* g_runFrames[PET_COUNT][RUN_POSES];
static int g_fullscreenHidden;
static int g_tick;
static unsigned long long g_lastUpdateMs;
static unsigned int g_clockAccumulator;
static int g_interactionCooldown;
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
  number = negative ? (unsigned int)(-value) : (unsigned int)value;
  do { reverse[n++] = (WCHAR)('0' + number % 10u); number /= 10u; } while (number && n < 23u);
  UINT p = 0;
  if (negative && p + 1 < capacity) out[p++] = '-';
  while (n && p + 1 < capacity) out[p++] = reverse[--n];
  out[p] = 0;
}


static DWORD read_u32(const BYTE* p) {
  return (DWORD)p[0] | ((DWORD)p[1] << 8) | ((DWORD)p[2] << 16) | ((DWORD)p[3] << 24);
}

static void init_settings_path(void) {
  WCHAR base[560];
  DWORD count;
  mem_zero(base, sizeof(base));
  count = CALL(GetEnvironmentVariableW)(W("APPDATA"), base, 520u);
  if (!count || count >= 520u) wide_copy(base, W("."), 520u);
  wide_append(base, W("\\mknkDesktopCats"), 560u);
  CALL(CreateDirectoryW)(base, NULLPTR);
  wide_copy(g_settingsPath, base, 640u);
  wide_append(g_settingsPath, W("\\settings.ini"), 640u);
}

static int read_setting(const WCHAR* key, int fallback) {
  return (int)CALL(GetPrivateProfileIntW)(W("desktop-cats"), key, fallback, g_settingsPath);
}

static void write_setting(const WCHAR* key, int value) {
  WCHAR number[32];
  int_to_wide(value, number, 32u);
  CALL(WritePrivateProfileStringW)(W("desktop-cats"), key, number, g_settingsPath);
}

static void load_settings(void) {
  g_settings.yuriVisible = read_setting(W("yuri-visible"), 1) != 0;
  g_settings.onyankoponVisible = read_setting(W("onyankopon-visible"), 1) != 0;
  g_settings.paused = read_setting(W("paused"), 0) != 0;
  g_settings.clickThrough = read_setting(W("click-through"), 0) != 0;
  g_settings.autoHideFullscreen = read_setting(W("auto-hide-fullscreen"), 1) != 0;
  g_settings.sizeIndex = int_clamp(read_setting(W("size"), 1), 0, 2);
  g_settings.speedIndex = int_clamp(read_setting(W("speed"), 1), 0, 2);
  g_settings.yuriX = read_setting(W("yuri-x"), -30000);
  g_settings.yuriY = read_setting(W("yuri-y"), -30000);
  g_settings.onyankoponX = read_setting(W("onyankopon-x"), -30000);
  g_settings.onyankoponY = read_setting(W("onyankopon-y"), -30000);
}

static void save_settings(void) {
  write_setting(W("yuri-visible"), g_pets[0].visible);
  write_setting(W("onyankopon-visible"), g_pets[1].visible);
  write_setting(W("paused"), g_settings.paused);
  write_setting(W("click-through"), g_settings.clickThrough);
  write_setting(W("auto-hide-fullscreen"), g_settings.autoHideFullscreen);
  write_setting(W("size"), g_settings.sizeIndex);
  write_setting(W("speed"), g_settings.speedIndex);
  write_setting(W("yuri-x"), g_pets[0].x);
  write_setting(W("yuri-y"), g_pets[0].baseY);
  write_setting(W("onyankopon-x"), g_pets[1].x);
  write_setting(W("onyankopon-y"), g_pets[1].baseY);
}

static int decode_sprites(const BYTE* blob, SIZE_T blobSize) {
  const DWORD expectedPixels = SOURCE_W * SOURCE_H;
  const int baseFrames = PET_COUNT * FRAME_COUNT;
  const int firstRun = baseFrames + ONYANKOPON_EXTRA_POSES;
  const int totalFrames = firstRun + PET_COUNT * RUN_POSES;
  const SIZE_T headerSize = 28u + (SIZE_T)totalFrames * 8u;
  if (blobSize < headerSize || blob[0] != 'M' || blob[1] != 'K' || blob[2] != 'C' || blob[3] != 'T') return 0;
  if (read_u32(blob + 4) != 2u || read_u32(blob + 8) != SOURCE_W || read_u32(blob + 12) != SOURCE_H) return 0;
  if (read_u32(blob + 16) != PET_COUNT || read_u32(blob + 20) != FRAME_COUNT ||
      read_u32(blob + 24) != (DWORD)(totalFrames - baseFrames)) return 0;

  g_spriteMemory = (BYTE*)CALL(HeapAlloc)(g_heap, HEAP_ZERO_MEMORY,
    (SIZE_T)totalFrames * expectedPixels * 4u);
  if (!g_spriteMemory) return 0;

  for (int index = 0; index < totalFrames; index++) {
    DWORD offset = read_u32(blob + 28 + index * 8);
    DWORD size = read_u32(blob + 32 + index * 8);
    BYTE* dest = g_spriteMemory + (SIZE_T)index * expectedPixels * 4u;
    DWORD pixel = 0;
    if (offset < headerSize || (SIZE_T)offset + size > blobSize) return 0;
    const BYTE* source = blob + offset;
    const BYTE* end = source + size;
    while (source < end && pixel < expectedPixels) {
      BYTE tag = *source++;
      DWORD run = tag & 0x7Fu;
      if (!run || pixel + run > expectedPixels) return 0;
      if (!(tag & 0x80u)) {
        DWORD bytes = run * 4u;
        if ((SIZE_T)(end - source) < bytes) return 0;
        mem_copy(dest + (SIZE_T)pixel * 4u, source, bytes);
        source += bytes;
      }
      pixel += run;
    }
    if (pixel != expectedPixels || source != end) return 0;
    if (index < baseFrames) g_frames[index / FRAME_COUNT][index % FRAME_COUNT] = dest;
    else if (index < firstRun) g_onyankoponExtra[index - baseFrames] = dest;
    else {
      int run = index - firstRun;
      g_runFrames[run / RUN_POSES][run % RUN_POSES] = dest;
    }
  }
  return 1;
}

static int init_sprites(void) {
  return decode_sprites(_binary_sprites_rle_start,
                        (SIZE_T)(_binary_sprites_rle_end - _binary_sprites_rle_start));
}

static void free_sprites(void) {
  if (g_spriteMemory) CALL(HeapFree)(g_heap, 0, g_spriteMemory);
  g_spriteMemory = NULLPTR;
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

static int frame_count_for_pet(int petId) {
  return FRAME_COUNT + (petId == 1 ? ONYANKOPON_EXTRA_POSES : 0) + RUN_POSES;
}

static const BYTE* frame_pixels(int petId, int frame) {
  if (frame < FRAME_COUNT) return g_frames[petId][frame];
  int firstRun = frame_count_for_pet(petId) - RUN_POSES;
  if (frame < firstRun) return g_onyankoponExtra[frame - FRAME_COUNT];
  return g_runFrames[petId][frame - firstRun];
}

static void create_frame_cache(Pet* pet, int size) {
  SIZE_T frameBytes = (SIZE_T)size * size * 4u;
  int count = frame_count_for_pet(pet->id);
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
  if (pet->bitmap) {
    CALL(SelectObject)(pet->memdc, pet->oldBitmap);
    CALL(DeleteObject)(pet->bitmap);
    pet->bitmap = NULLPTR;
    pet->pixels = NULLPTR;
    pet->surfaceSize = 0;
    pet->rendered = 0;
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
  if (!bitmap || !pixels) return 0;
  pet->bitmap = bitmap;
  pet->oldBitmap = CALL(SelectObject)(pet->memdc, bitmap);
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
  pet->pixels = NULLPTR;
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
  static const BYTE widths[13] = {5, 11, 15, 17, 17, 15, 13, 11, 9, 7, 5, 3, 1};
  int size = pet->surfaceSize;
  for (int row = 0; row < 13; row++) {
    int width = widths[row] * scale;
    int start = centerX - width / 2;
    int y = topY + row * scale;
    for (int yy = 0; yy < scale; yy++) {
      int py = y + yy;
      if (py < 0 || py >= size) continue;
      for (int x = 0; x < width; x++) {
        int px = start + x;
        if (px < 0 || px >= size) continue;
        blend_pixel(pet->pixels + ((SIZE_T)py * size + px) * 4u, red, green, blue, 232);
      }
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
    frame = frame_count_for_pet(pet->id) - RUN_POSES + run_pose(&pet->reference);
  } else if (pet->id == 1 && frame < FRAME_SIT) {
    int subpose = onyankopon_subpose(&pet->reference);
    if (subpose) frame = FRAME_COUNT + frame * (ONYANKOPON_WALK_POSES_PER_FRAME - 1u) + subpose - 1;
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
    int index = frame + (pet->direction < 0 ? frame_count_for_pet(pet->id) : 0);
    mem_copy(pet->pixels, pet->frameCache + index * frameBytes, frameBytes);
  } else {
    scale_sprite(pet->pixels, frame_pixels(pet->id, frame), size, pet->direction);
  }
  if (hearts & 1) {
    int scale = size >= 270 ? 2 : 1;
    draw_heart(pet, size / 2, 8, scale, 255, 92, 156);
    if (hearts & 2) draw_heart(pet, size / 2 + size / 7, 30, 1, 255, 156, 196);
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
  pet->x = int_clamp(pet->x, area.left, int_max(area.left, area.right - size));
  pet->baseY = int_clamp(pet->baseY, area.top, int_max(area.top, area.bottom - ground_offset(pet->id, size)));
  if (!pet->dragging) pet->y = pet->baseY - pet_behavior_jump_offset(&pet->behavior, size);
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
  for (int i = 0; i < PET_COUNT; i++) {
    g_pets[i].previousX = g_pets[i].x;
    g_pets[i].previousY = g_pets[i].y;
  }
  render_pet(&g_pets[0]);
  render_pet(&g_pets[1]);
  save_settings();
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
  g_pets[0].y = g_pets[0].baseY;
  g_pets[1].y = g_pets[1].baseY;
  clamp_pet_to_work_area(&g_pets[0]);
  clamp_pet_to_work_area(&g_pets[1]);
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

static void begin_pet_state(Pet* pet, int state) {
  pet_behavior_begin(&pet->behavior, state);
  pet->frame = pet_behavior_frame(&pet->behavior, pet->reference.slot);
  pet->y = pet->baseY;
  pet->motionFresh = 1;
}

/* Behavior selects the pose family; only a walking family advances the
   supplied eight-frame clock. Resting never consumes that clock. */
static void update_pet(Pet* pet) {
  if (!pet->visible || pet->dragging || g_settings.paused || g_fullscreenHidden) return;
  if (pet->loveTicks > 0) pet->loveTicks--;
  pet_behavior_tick(&pet->behavior);
  if (!pet->behavior.elapsedTicks) pet->motionFresh = 1;
  pet->frame = pet_behavior_frame(&pet->behavior, pet->reference.slot);
  pet->y = pet->baseY - pet_behavior_jump_offset(&pet->behavior, g_sizes[g_settings.sizeIndex]);
}

static void maybe_start_interaction(void) {
  int size = g_sizes[g_settings.sizeIndex];
  Pet* a = &g_pets[0];
  Pet* b = &g_pets[1];
  if (!a->visible || !b->visible || a->dragging || b->dragging ||
      g_settings.paused || g_fullscreenHidden) return;
  if (g_interactionCooldown > 0) { g_interactionCooldown--; return; }
  if (!pet_behavior_moves(&a->behavior) || !pet_behavior_moves(&b->behavior)) return;
  if (int_abs((a->x + size / 2) - (b->x + size / 2)) < size * 2 / 3 &&
      int_abs(a->baseY - b->baseY) < size / 3) {
    if (a->x < b->x) { a->direction = 1; b->direction = -1; }
    else { a->direction = -1; b->direction = 1; }
    begin_pet_state(a, STATE_ALERT);
    begin_pet_state(b, STATE_ALERT);
    a->loveTicks = b->loveTicks = 64;
    g_interactionCooldown = 600;
  }
}

static void update_simulation(void) {
  g_tick++;
  if ((g_tick % 10) == 0) {
    int shouldHide = g_settings.autoHideFullscreen && foreground_is_fullscreen();
    if (shouldHide != g_fullscreenHidden) {
      g_fullscreenHidden = shouldHide;
      if (!shouldHide) for (int i = 0; i < PET_COUNT; i++) g_pets[i].motionFresh = 1;
      update_visibility();
    }
  }
  if (g_fullscreenHidden) return;

  update_pet(&g_pets[0]);
  update_pet(&g_pets[1]);
  maybe_start_interaction();
}

/* Poses keep their source coordinates; continuous window movement shares
   their clock, with a fixed per-cat floor offset only for placement. */
static void update_reference_walk(Pet* pet, unsigned int elapsed) {
  RECT area;
  if (!pet->visible || pet->dragging || g_settings.paused || g_fullscreenHidden) return;
  if (!pet_behavior_moves(&pet->behavior)) return;
  /* Time spent in the previous resting action must not advance a new walk. */
  if (pet->motionFresh) { pet->motionFresh = 0; elapsed = 0; }
  if (pet->behavior.state == STATE_RUN) elapsed *= 2u;
  int galloping = uses_run_gait(pet->behavior.state, g_settings.speedIndex);
  if (galloping) run_advance(&pet->reference, elapsed, g_speeds[g_settings.speedIndex]);
  else reference_advance(&pet->reference, elapsed, g_speeds[g_settings.speedIndex]);
  int size = g_sizes[g_settings.sizeIndex];
  get_work_area(pet, &area);
  unsigned int stride = pet->id == 1 ? ONYANKOPON_STRIDE : REFERENCE_STRIDE;
  if (galloping) stride = RUN_STRIDE;
  int step = reference_step_pixels(&pet->reference, (unsigned int)size, stride);
  pet->x += pet->direction * step;
  int right = int_max(area.left, area.right - size);
  if (pet->x <= area.left) { pet->x = area.left; pet->direction = 1; }
  else if (pet->x >= right) { pet->x = right; pet->direction = -1; }
  pet->baseY = int_clamp(pet->baseY, area.top, int_max(area.top, area.bottom - ground_offset(pet->id, size)));
  pet->y = pet->baseY;
  pet->previousX = pet->x; pet->previousY = pet->y;
  pet->frame = walk_frames[pet->reference.slot];
}

static void refresh_timer(void) {
  UINT wanted = 200u;
  if (!g_fullscreenHidden && !g_settings.paused) {
    for (int i = 0; i < PET_COUNT; i++) {
      Pet* pet = &g_pets[i];
      if (!pet->visible || pet->dragging) continue;
      int state = pet->behavior.state;
      if (state == STATE_RUN && g_settings.speedIndex == 2) {
        wanted = RUN_FAST_TIMER_MS;
        break;
      }
      if (pet_behavior_moves(&pet->behavior) || state == STATE_JUMP)
        wanted = TIMER_MS;
      else if (wanted > SIMULATION_MS && (state == STATE_SIT || state == STATE_PAW || state >= STATE_TILT))
        wanted = SIMULATION_MS;
    }
  }
  if (g_controller && wanted != g_timerMs &&
      CALL(SetTimer)(g_controller, TIMER_ID, wanted, NULLPTR)) g_timerMs = wanted;
}

/* Behavior/hearts/fullscreen checks run at 50 ms. Each cat advances at most one
   supplied pose per presentation event, even after a scheduler stall. */
static void update_all(void) {
  unsigned long long now = CALL(GetTickCount64)();
  unsigned long long elapsed = now - g_lastUpdateMs;
  g_lastUpdateMs = now;
  if (elapsed > 250u) elapsed = 250u;
  g_clockAccumulator += (unsigned int)elapsed;
  while (g_clockAccumulator >= SIMULATION_MS) {
    g_clockAccumulator -= SIMULATION_MS;
    for (int i = 0; i < PET_COUNT; i++) {
      g_pets[i].previousX = g_pets[i].x;
      g_pets[i].previousY = g_pets[i].y;
    }
    update_simulation();
  }
  for (int i = 0; i < PET_COUNT; i++) update_reference_walk(&g_pets[i], (unsigned int)elapsed);
  render_pet(&g_pets[0]);
  render_pet(&g_pets[1]);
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
  if (!menu || !sizes || !speeds) return;
  CALL(AppendMenuW)(menu, MF_STRING | 0x0001u, 0, (const WCHAR*)APP_TITLE_VERSION_W);
  CALL(AppendMenuW)(menu, MF_STRING | 0x0001u, 0, W("ネコシステム社・歩行とくつろぎ"));
  CALL(AppendMenuW)(menu, MF_SEPARATOR, 0, NULLPTR);
  append_checked_item(menu, ID_YURI_VISIBLE, W("ゆりちゃんを表示"), g_pets[0].visible);
  append_checked_item(menu, ID_ONY_VISIBLE, W("オニャンコポンを表示"), g_pets[1].visible);
  append_checked_item(menu, ID_PAUSE, W("動きを一時停止"), g_settings.paused);
  append_checked_item(menu, ID_CLICK_THROUGH, W("クリックをすり抜ける"), g_settings.clickThrough);

  HMENU yuriActions = create_actions_menu(0, ID_YURI_ACTION_BASE);
  HMENU onyActions = create_actions_menu(1, ID_ONY_ACTION_BASE);
  if (yuriActions) CALL(AppendMenuW)(menu, MF_POPUP, (UINT_PTR)yuriActions, W("ゆりちゃんの動作"));
  if (onyActions) CALL(AppendMenuW)(menu, MF_POPUP, (UINT_PTR)onyActions, W("オニャンコポンの動作"));

  append_checked_item(sizes, ID_SIZE_SMALL, W("小さめ"), g_settings.sizeIndex == 0);
  append_checked_item(sizes, ID_SIZE_NORMAL, W("ふつう"), g_settings.sizeIndex == 1);
  append_checked_item(sizes, ID_SIZE_LARGE, W("大きめ"), g_settings.sizeIndex == 2);
  CALL(AppendMenuW)(menu, MF_POPUP, (UINT_PTR)sizes, W("大きさ"));

  append_checked_item(speeds, ID_SPEED_SLOW, W("ゆっくり"), g_settings.speedIndex == 0);
  append_checked_item(speeds, ID_SPEED_NORMAL, W("ふつう"), g_settings.speedIndex == 1);
  append_checked_item(speeds, ID_SPEED_FAST, W("元気"), g_settings.speedIndex == 2);
  CALL(AppendMenuW)(menu, MF_POPUP, (UINT_PTR)speeds, W("動く速さ"));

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
    create_pet_surface(&g_pets[i], newSize);
    clamp_pet_to_work_area(&g_pets[i]);
    g_pets[i].previousX = g_pets[i].x;
    g_pets[i].previousY = g_pets[i].y;
  }
  update_visibility();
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
        CALL(MessageBoxW)(NULLPTR, W("自動起動の設定を変更できませんでした。"), W("mknkDesktopCats"), 0x10u);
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
  mem_zero(&g_tray, sizeof(g_tray));
  g_tray.cbSize = sizeof(g_tray);
  g_tray.hWnd = g_controller;
  g_tray.uID = 1;
  g_tray.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
  g_tray.uCallbackMessage = WM_TRAY;
  g_tray.hIcon = CALL(LoadIconW)(NULLPTR, IDI_APPLICATION);
  wide_copy(g_tray.szTip, (const WCHAR*)APP_TITLE_VERSION_W, 128u);
  g_trayAdded = CALL(Shell_NotifyIconW)(NIM_ADD, &g_tray) != 0;
}

static void remove_tray_icon(void) {
  if (g_trayAdded) CALL(Shell_NotifyIconW)(NIM_DELETE, &g_tray);
  g_trayAdded = 0;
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
      update_all();
      CALL(GetCursorPos)(&pet->dragCursor);
      pet->dragWindowX = pet->x;
      pet->dragWindowY = pet->y;
      pet->dragBaseY = pet->baseY;
      pet->dragging = 1;
      pet->dragMoved = 0;
      CALL(SetCapture)(hwnd);
      refresh_timer();
      return 0;
    case WM_MOUSEMOVE:
      if (pet->dragging) {
        POINT cursor;
        CALL(GetCursorPos)(&cursor);
        int dx = cursor.x - pet->dragCursor.x;
        int dy = cursor.y - pet->dragCursor.y;
        if (int_abs(dx) > 2 || int_abs(dy) > 2) pet->dragMoved = 1;
        pet->x = pet->dragWindowX + dx;
        pet->y = pet->dragWindowY + dy;
        pet->baseY = pet->dragBaseY + dy;
        pet->previousX = pet->x;
        pet->previousY = pet->y;
        render_pet(pet);
      }
      return 0;
    case WM_LBUTTONUP:
      if (pet->dragging) {
        update_all();
        pet->dragging = 0;
        CALL(ReleaseCapture)();
        clamp_pet_to_work_area(pet);
        pet->previousX = pet->x;
        pet->previousY = pet->y;
        if (!pet->dragMoved && !g_settings.paused) {
          pet->loveTicks = 70;
          begin_pet_state(pet, STATE_PAW);
        }
        save_settings();
        render_pet(pet);
        refresh_timer();
      }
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
    case WM_CAPTURECHANGED:
    case WM_CANCELMODE:
      if (pet->dragging) {
        update_all();
        pet->dragging = 0;
        if (msg == WM_CANCELMODE) CALL(ReleaseCapture)();
        clamp_pet_to_work_area(pet);
        render_pet(pet);
        refresh_timer();
        save_settings();
      }
      return 0;
    case WM_RBUTTONUP: {
      POINT cursor;
      CALL(GetCursorPos)(&cursor);
      show_context_menu(cursor.x, cursor.y);
      return 0;
    }
    case WM_CLOSE:
      pet->visible = 0;
      update_visibility();
      save_settings();
      return 0;
    default:
      return CALL(DefWindowProcW)(hwnd, msg, wParam, lParam);
  }
}

static LRESULT MSABI ControllerProc(HWND hwnd, UINT msg, WPARAM wParam, LPARAM lParam) {
  switch (msg) {
    case WM_CREATE:
      g_lastUpdateMs = CALL(GetTickCount64)();
      CALL(SetTimer)(hwnd, TIMER_ID, TIMER_MS, NULLPTR);
      g_timerMs = TIMER_MS;
      return 0;
    case WM_TIMER:
      if ((UINT_PTR)wParam == TIMER_ID) update_all();
      return 0;
    case WM_COMMAND:
      handle_menu(LOWORD(wParam));
      return 0;
    case WM_TRAY: {
      UINT event = (UINT)lParam;
      if (event == WM_RBUTTONUP || event == WM_CONTEXTMENU) {
        POINT cursor;
        CALL(GetCursorPos)(&cursor);
        show_context_menu(cursor.x, cursor.y);
      } else if (event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK) {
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
  mem_zero(&windowClass, sizeof(windowClass));
  windowClass.cbSize = sizeof(windowClass);
  windowClass.style = CS_DBLCLKS;
  windowClass.lpfnWndProc = PetProc;
  windowClass.hInstance = g_instance;
  windowClass.hIcon = CALL(LoadIconW)(NULLPTR, IDI_APPLICATION);
  windowClass.hIconSm = windowClass.hIcon;
  windowClass.hCursor = CALL(LoadCursorW)(NULLPTR, IDC_ARROW);
  windowClass.lpszClassName = W("mknkDesktopCats.Pet");
  if (!CALL(RegisterClassExW)(&windowClass)) return 0;

  mem_zero(&windowClass, sizeof(windowClass));
  windowClass.cbSize = sizeof(windowClass);
  windowClass.lpfnWndProc = ControllerProc;
  windowClass.hInstance = g_instance;
  windowClass.hIcon = CALL(LoadIconW)(NULLPTR, IDI_APPLICATION);
  windowClass.hCursor = CALL(LoadCursorW)(NULLPTR, IDC_ARROW);
  windowClass.lpszClassName = W("mknkDesktopCats.Controller");
  return CALL(RegisterClassExW)(&windowClass) != 0;
}

__attribute__((noreturn)) void MSABI WinMainCRTStartup(void) {
  MSG message;
  int result;
  g_heap = CALL(GetProcessHeap)();
  CALL(SetProcessDPIAware)();
  g_singleInstance = CALL(CreateMutexW)(NULLPTR, FALSE, W("Local\\mknkDesktopCats.Singleton"));
  if (g_singleInstance && CALL(GetLastError)() == ERROR_ALREADY_EXISTS) {
    CALL(MessageBoxW)(NULLPTR, W("ゆりちゃんとオニャンコポンは、すでにデスクトップにいます。"),
                      W("mknkDesktopCats"), 0x40u);
    CALL(CloseHandle)(g_singleInstance);
    CALL(ExitProcess)(0);
  }

  init_settings_path();
  load_settings();
  if (!init_sprites()) {
    CALL(MessageBoxW)(NULLPTR, W("内蔵されている猫の画像を読み込めませんでした。"),
                      W("mknkDesktopCats"), 0x10u);
    CALL(ExitProcess)(2);
  }
  g_instance = CALL(GetModuleHandleW)(NULLPTR);
  if (!register_window_classes()) {
    CALL(MessageBoxW)(NULLPTR, W("ウィンドウの初期化に失敗しました。"), W("mknkDesktopCats"), 0x10u);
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
      CALL(MessageBoxW)(NULLPTR, W("猫の表示ウィンドウを作成できませんでした。"),
                        W("mknkDesktopCats"), 0x10u);
      CALL(DestroyWindow)(g_controller);
      break;
    }
  }

  if (g_pets[0].hwnd && g_pets[1].hwnd) {
    init_pet_positions();
    for (int i = 0; i < PET_COUNT; i++) {
      g_pets[i].previousX = g_pets[i].x;
      g_pets[i].previousY = g_pets[i].y;
    }
    add_tray_icon();
    update_visibility();
  }

  while ((result = CALL(GetMessageW)(&message, NULLPTR, 0, 0)) > 0) {
    CALL(TranslateMessage)(&message);
    CALL(DispatchMessageW)(&message);
  }

  for (int i = 0; i < PET_COUNT; i++) destroy_pet_surface(&g_pets[i]);
  free_sprites();
  if (g_singleInstance) CALL(CloseHandle)(g_singleInstance);
  CALL(ExitProcess)(result < 0 ? 5u : 0u);
  for (;;) { }
}
