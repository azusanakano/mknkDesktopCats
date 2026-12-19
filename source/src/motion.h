#ifndef MKNK_MOTION_H
#define MKNK_MOTION_H

#include "win32_min.h"
#include "pet_behavior.h"
#include "reference_walk.h"

/* Mirrors src/rust/motion.rs. All fields are initialized before a call.
   Exclusive borrows of the two distinct pets and the clock end on return. */
typedef struct PetMotion {
  int x, y, baseY, direction;
  PetBehavior behavior;
  unsigned int behaviorMs;
  int motionFresh, frame, loveTicks;
  ReferenceWalk reference;
} PetMotion;

typedef struct Meeting {
  int cooldown;
  unsigned int elapsed;
} Meeting;

_Static_assert(sizeof(PetMotion) == 64 && sizeof(Meeting) == 8 && sizeof(RECT) == 16, "motion ABI");

void motion_begin(PetMotion* motion, int state);
void motion_simulate(PetMotion* a, PetMotion* b, Meeting* meeting,
                     int activeA, int activeB, int size, unsigned int elapsed);
void motion_walk(PetMotion* motion, const RECT* bounds, int size, int speedIndex,
                 unsigned int walkStride, unsigned int elapsed);

#endif
