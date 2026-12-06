/* Export the desktop pose sequence at its default display size for the offline viewer. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif
#include "../src/gesture_animation.h"

enum { SOURCE_SIDE = 425, DISPLAY_SIDE = 224 };
static unsigned char source[SOURCE_SIDE * SOURCE_SIDE * 4];
static unsigned char pixels[DISPLAY_SIDE * DISPLAY_SIDE * 4];

int main(int argc, char **argv) {
  static const struct { const char *name; int state; } actions[] = {
    {"sit", STATE_SIT}, {"paw", STATE_PAW}, {"tilt", STATE_TILT},
    {"bow", STATE_BOW}, {"look", STATE_LOOK}, {"review", STATE_REVIEW},
    {"type", STATE_TYPE}
  };
  if (argc != 3) return 1;
  int cat = atoi(argv[1]), state = -1;
  for (size_t i = 0; i < sizeof(actions) / sizeof(actions[0]); ++i)
    if (!strcmp(argv[2], actions[i].name)) state = actions[i].state;
  if (cat < 0 || cat > 1 || state < 0) return 1;
#ifdef _WIN32
  _setmode(_fileno(stdin), _O_BINARY);
  _setmode(_fileno(stdout), _O_BINARY);
#endif
  if (fread(source, 1, sizeof(source), stdin) != sizeof(source)) return 1;
  PetBehavior behavior = {0};
  pet_behavior_begin(&behavior, state);
  const unsigned int duration = behavior.ticksRemaining;
  for (unsigned int t = 0; t < duration; ++t) {
    int pose = gesture_pose(state, t);
    if (pose) {
      gesture_render(pixels, source, DISPLAY_SIDE, 1, cat, pose);
    } else {
      for (int y = 0; y < DISPLAY_SIDE; ++y) for (int x = 0; x < DISPLAY_SIDE; ++x) {
        int offset = (y * SOURCE_SIDE / DISPLAY_SIDE * SOURCE_SIDE + x * SOURCE_SIDE / DISPLAY_SIDE) * 4;
        memcpy(pixels + (y * DISPLAY_SIDE + x) * 4, source + offset, 4);
      }
    }
    if (fwrite(pixels, 1, sizeof(pixels), stdout) != sizeof(pixels)) return 1;
  }
  return fflush(stdout) == 0 ? 0 : 1;
}
