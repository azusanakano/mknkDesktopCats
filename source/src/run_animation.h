#ifndef MKNK_RUN_ANIMATION_H
#define MKNK_RUN_ANIMATION_H

#include "pet_behavior.h"
#include "reference_walk.h"

#define RUN_POSES 16u
#define RUN_STRIDE 144u
#define RUN_FAST_TIMER_MS 16u

int uses_run_gait(int state, int speedIndex);
int run_pose(const ReferenceWalk* clock);
void run_advance(ReferenceWalk* clock, unsigned int elapsed, int speed);

#endif
