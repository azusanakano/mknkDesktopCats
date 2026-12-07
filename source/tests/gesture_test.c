#include <assert.h>
#include <stdio.h>
#include <string.h>
#include "gesture_animation.h"

enum { SIDE = 425 };
typedef unsigned char Raster[SIDE][SIDE][4];
static Raster original, right, left;

int main(void) {
  /* A coordinate-dependent, premultiplied image makes local deformation
     observable and exposes any lost edge coverage during interpolation. */
  for (int y = 32; y < 349; y++) for (int x = 45; x < 370; x++) {
    original[y][x][3] = (unsigned char)(128 + (x + y) % 128);
    original[y][x][0] = (unsigned char)(x % 128);
    original[y][x][1] = (unsigned char)(y % 128);
    original[y][x][2] = (unsigned char)((x + y) % 128);
  }

  static const int states[] = {STATE_SIT, STATE_TILT, STATE_BOW, STATE_LOOK,
                               STATE_REVIEW, STATE_PAW, STATE_TYPE};
  static const int ticks[] = {14, 16, 18, 20, 12, 6, 5};
  for (int pet = 0; pet < 2; pet++) {
    gesture_render(&right[0][0][0], &original[0][0][0], SIDE, 1, pet, 0);
    assert(memcmp(right, original, sizeof original) == 0);
    for (unsigned int i = 0; i < sizeof(states) / sizeof(states[0]); i++) {
      int pose = gesture_pose(states[i], ticks[i]);
      assert(pose != 0);
      gesture_render(&right[0][0][0], &original[0][0][0], SIDE, 1, pet, pose);
      gesture_render(&left[0][0][0], &original[0][0][0], SIDE, -1, pet, pose);
      int changes = 0;
      for (int y = 0; y < SIDE; y++) for (int x = 0; x < SIDE; x++) {
        assert(memcmp(right[y][x], left[y][SIDE - 1 - x], 4) == 0);
        if (memcmp(right[y][x], original[y][x], 4)) changes++;
        for (int c = 0; c < 3; c++) assert(right[y][x][c] <= right[y][x][3]);
        if (y >= 350 || x > 315) assert(memcmp(right[y][x], original[y][x], 4) == 0);
      }
      assert(changes > 50);
      if (states[i] == STATE_PAW) {
        /* The reaching foreleg moves. The second paw stays planted beneath it. */
        int tipX = pet ? 77 : 94, tipY = pet ? 289 : 306;
        assert(memcmp(right[tipY - 25][tipX], original[tipY - 25][tipX], 4) != 0);
        assert(memcmp(right[330][140], original[330][140], 4) == 0);
      } else if (states[i] == STATE_TYPE) {
        assert(!gesture_pose(STATE_TYPE, 0) && !gesture_pose(STATE_TYPE, 6));
        assert(memcmp(right[326], original[326], (SIDE - 326) * sizeof right[0]) == 0);
        assert(memcmp(right[315][222], original[315][222], 4) != 0);
        assert(memcmp(right[303][264], original[303][264], 4) == 0);
        int farTap = gesture_pose(STATE_TYPE, 9);
        gesture_render(&right[0][0][0], &original[0][0][0], SIDE, 1, pet, farTap);
        assert(memcmp(right[303][264], original[303][264], 4) != 0);
        assert(memcmp(right[315][222], original[315][222], 4) == 0);
      } else if (states[i] == STATE_SIT) {
        assert(memcmp(right[200], original[200], sizeof right[200]) == 0);
        assert(!gesture_pose(STATE_SIT, 10) && !gesture_pose(STATE_SIT, 24));
      }
    }
  }
  puts("gesture renderer: distinct poses, original at rest, both orientations, anchored feet and premultiplied alpha PASS");
  return 0;
}
