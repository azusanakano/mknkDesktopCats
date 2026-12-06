#ifndef MKNK_RUN_ANIMATION_H
#define MKNK_RUN_ANIMATION_H

#include "pet_behavior.h"
#include "reference_walk.h"

#define RUN_POSES 16u
#define RUN_STRIDE 144u
#define RUN_FAST_TIMER_MS 16u

static int uses_run_gait(int state, int speedIndex) {
  return state == STATE_RUN || (state == STATE_WALK && speedIndex == 2);
}

static int run_pose(const ReferenceWalk* clock) {
  return clock->slot * 2 + (clock->phaseUnits >= REFERENCE_FRAME_UNITS / 2);
}

/* Each half of a walk slot is one full-body gallop pose. Limit a late
   update to one pose so skipped flight/landing images never turn into a
   horizontal jump. Distance uses the units reference_advance accepted. */
static void run_advance(ReferenceWalk* clock, unsigned int elapsed, int speed) {
  unsigned int maxElapsed = (REFERENCE_FRAME_UNITS / 2u) / (unsigned int)speed;
  reference_advance(clock, elapsed < maxElapsed ? elapsed : maxElapsed, speed);
}

#endif
