/* Run this same driver against v1.12.6 (3deab11) to reproduce the digests
   in verify_preserved.mjs. Emit little-endian values, never struct padding. */
#include <assert.h>
#include <stdio.h>
#include <string.h>
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif
#include "gesture_animation.h"
#include "run_animation.h"

static void emit(unsigned int value) {
  for (int shift = 0; shift < 32; shift += 8) putchar((value >> shift) & 255u);
}

static void gait(void) {
  const unsigned int elapsed[] = {0, 1, 16, 33, 50, 100, 149, 150, 249, 250, 251, ~0u};
  for (int speed = 1; speed <= 3; speed++)
    for (int slot = 0; slot < 8; slot++)
      for (unsigned int phase = 0; phase < 300; phase++)
        for (size_t i = 0; i < sizeof elapsed / sizeof elapsed[0]; i++)
          for (int run = 0; run <= 1; run++) {
            ReferenceWalk c = {phase, 102371, 0, slot};
            if (run) run_advance(&c, elapsed[i], speed);
            else reference_advance(&c, elapsed[i], speed);
            emit(c.slot); emit(c.phaseUnits); emit(c.motionUnits); emit(run_pose(&c));
            emit(reference_step_pixels(&c, 224, run ? RUN_STRIDE :
                                       slot % 2 ? ONYANKOPON_STRIDE : REFERENCE_STRIDE));
            emit(c.distanceRemainder); emit(c.motionUnits);
          }
}

static void behavior(void) {
  for (int state = 0; state < STATE_COUNT; state++) {
    PetBehavior b;
    pet_behavior_init(&b, state * 2654435761u, 0);
    pet_behavior_begin(&b, state);
    for (int t = 0; t < 10000; t++) {
      emit(b.state); emit(b.ticksRemaining); emit(b.elapsedTicks); emit(b.randomState);
      emit(pet_behavior_moves(&b)); emit(pet_behavior_frame(&b, t % 8));
      emit(pet_behavior_jump_offset(&b, 176)); emit(pet_behavior_jump_offset(&b, 224));
      emit(pet_behavior_jump_offset(&b, 288)); emit(gesture_pose(b.state, b.elapsedTicks));
      pet_behavior_tick(&b);
    }
  }
}

static void gestures(void) {
  static unsigned char source[425 * 425 * 4], output[224 * 224 * 4], seen[256];
  for (size_t i = 0; i < sizeof source; i++)
    source[i] = (i % 4 == 3) ? 255 : (unsigned char)(i * 37 + i / 425);
  for (int state = 0; state < STATE_COUNT; state++)
    for (unsigned int t = 0; t < 256; t++) {
      int pose = gesture_pose(state, t);
      emit(pose);
      assert(pose >= 0 && pose < 256);
      if (seen[pose]) continue;
      seen[pose] = 1;
      for (int cat = 0; cat < 2; cat++) for (int dir = -1; dir <= 1; dir += 2) {
        gesture_render(output, source, 224, dir, cat, pose);
        if (fwrite(output, 1, sizeof output, stdout) != sizeof output) return;
      }
    }
}

int main(int argc, char** argv) {
  if (argc != 2) return 1;
#ifdef _WIN32
  if (_setmode(_fileno(stdout), _O_BINARY) == -1) return 1;
#endif
  if (!strcmp(argv[1], "gait")) gait();
  else if (!strcmp(argv[1], "behavior")) behavior();
  else if (!strcmp(argv[1], "gestures")) gestures();
  else return 1;
  return fflush(stdout) != 0 || ferror(stdout);
}
