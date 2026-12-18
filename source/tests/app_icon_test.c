/* Exercise the actual notification-area registration with and without a small icon. */
#include <assert.h>
#include <stdio.h>
#include "../src/main.c"

static HICON expectedIcon;
static DWORD lastOperation;
static int fallbackLoads;
static int shellReady = 1;
static int requests;

static HICON MSABI load_icon(HINSTANCE instance, const WCHAR* resource) {
  assert(instance == g_instance && resource == APP_ICON_RESOURCE);
  fallbackLoads++;
  return expectedIcon;
}

static BOOL MSABI notify_icon(DWORD operation, NOTIFYICONDATAW* note) {
  assert(note->hWnd == g_controller && note->uID == 1);
  assert((note->uFlags & NIF_ICON) && note->hIcon == expectedIcon);
  lastOperation = operation;
  requests++;
  return shellReady;
}

void* __imp_LoadIconW = load_icon;
void* __imp_Shell_NotifyIconW = notify_icon;

int main(void) {
  g_controller = (HWND)1;
  g_instance = (HINSTANCE)2;
  expectedIcon = g_smallIcon = (HICON)3;
  add_tray_icon();
  assert(g_trayAdded && lastOperation == NIM_ADD && fallbackLoads == 0);
  remove_tray_icon();
  assert(!g_trayAdded && lastOperation == NIM_DELETE);
  g_smallIcon = NULLPTR;
  expectedIcon = (HICON)4;
  add_tray_icon();
  assert(g_trayAdded && lastOperation == NIM_ADD && fallbackLoads == 1);
  remove_tray_icon();
  shellReady = 0;
  add_tray_icon();
  assert(!g_trayAdded);
  int before = requests;
  shellReady = 1;
  retry_tray_icon(4999);
  assert(requests == before);
  retry_tray_icon(1);
  assert(g_trayAdded && requests == before + 1);
  retry_tray_icon(5000);
  assert(requests == before + 1);
  remove_tray_icon();
  puts("app icon: small icon sent to the tray, embedded icon fallback PASS");
  return 0;
}
