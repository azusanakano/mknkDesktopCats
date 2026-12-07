#ifndef MKNK_PET_BEHAVIOR_H
#define MKNK_PET_BEHAVIOR_H

/* Behavior uses the 50 ms simulation clock. The caller does not tick it
   while paused, hidden or dragged, so resting time resumes where it stopped. */
enum PetState {
  STATE_WALK = 0, STATE_SIT, STATE_SLEEP, STATE_STRETCH,
  STATE_PAW, STATE_JUMP, STATE_ALERT, STATE_RUN,
  STATE_TILT, STATE_BOW, STATE_LOOK, STATE_REVIEW, STATE_TYPE, STATE_COUNT
};

#define FRAME_SIT 8
#define FRAME_SLEEP 9
#define FRAME_STRETCH 10
#define FRAME_PAW 11
#define FRAME_JUMP 12
#define FRAME_ALERT 13
#define FRAME_TYPE 14
#define JUMP_TICKS 40u

/* A negative frame follows the walk clock. Chance is the percentage used
   when choosing the next action; waking from sleep always leads to stretch. */
static const struct PetAction {
  int frame;
  unsigned int ticks;
  unsigned int randomTicks;
  unsigned int chance;
} pet_actions[STATE_COUNT] = {
  [STATE_WALK]    = {-1,            100, 220, 38},
  [STATE_SIT]     = {FRAME_SIT,      45,  70, 12},
  [STATE_SLEEP]   = {FRAME_SLEEP,   110, 150,  9},
  [STATE_STRETCH] = {FRAME_STRETCH,  30,   0,  7},
  [STATE_PAW]     = {FRAME_PAW,      30,   0,  6},
  [STATE_JUMP]    = {FRAME_JUMP, JUMP_TICKS, 0, 3},
  [STATE_ALERT]   = {FRAME_ALERT,    35,  35,  4},
  [STATE_RUN]     = {-1,             45,  55,  4},
  [STATE_TILT]    = {FRAME_SIT,      52,   0,  4},
  [STATE_BOW]     = {FRAME_SIT,      40,   0,  3},
  [STATE_LOOK]    = {FRAME_SIT,      84,   0,  4},
  [STATE_REVIEW]  = {FRAME_SIT,      48,   0,  3},
  [STATE_TYPE]    = {FRAME_TYPE,      96,   0,  3}
};

typedef struct PetBehavior {
  int state;
  unsigned int ticksRemaining;
  unsigned int elapsedTicks;
  unsigned int randomState;
} PetBehavior;

static unsigned int pet_behavior_random(PetBehavior* behavior) {
  behavior->randomState = behavior->randomState * 1664525u + 1013904223u;
  return behavior->randomState;
}

static void pet_behavior_begin(PetBehavior* behavior, int state) {
  if (state < STATE_WALK || state >= STATE_COUNT) state = STATE_WALK;
  behavior->state = state;
  behavior->elapsedTicks = 0;
  const struct PetAction* action = &pet_actions[state];
  behavior->ticksRemaining = action->ticks;
  if (action->randomTicks)
    behavior->ticksRemaining += pet_behavior_random(behavior) % action->randomTicks;
}

static void pet_behavior_init(PetBehavior* behavior, unsigned int seed,
                              unsigned int initialWalkTicks) {
  behavior->randomState = seed;
  pet_behavior_begin(behavior, STATE_WALK);
  if (initialWalkTicks) behavior->ticksRemaining = initialWalkTicks;
}

static void pet_behavior_tick(PetBehavior* behavior) {
  if (behavior->ticksRemaining > 1u) {
    behavior->ticksRemaining--;
    behavior->elapsedTicks++;
    return;
  }
  if (behavior->state == STATE_SLEEP) {
    pet_behavior_begin(behavior, STATE_STRETCH);
    return;
  }
  unsigned int roll = pet_behavior_random(behavior) % 100u;
  int state = STATE_WALK;
  while (state < STATE_COUNT - 1 && roll >= pet_actions[state].chance) {
    roll -= pet_actions[state].chance;
    state++;
  }
  pet_behavior_begin(behavior, state);
}

static int pet_behavior_moves(const PetBehavior* behavior) {
  return behavior->state == STATE_WALK || behavior->state == STATE_RUN;
}

static int pet_behavior_frame(const PetBehavior* behavior, int walkSlot) {
  if (behavior->state >= STATE_WALK && behavior->state < STATE_COUNT) {
    int frame = pet_actions[behavior->state].frame;
    if (frame >= 0) return frame;
  }
  return walkSlot >= 0 && walkSlot < 8 ? walkSlot : 0;
}

static int pet_behavior_jump_offset(const PetBehavior* behavior, int size) {
  if (behavior->state != STATE_JUMP) return 0;
  unsigned int t = behavior->elapsedTicks;
  if (t >= JUMP_TICKS) return 0;
  /* Translate the complete jump image; never deform the painted body. */
  return (int)(4u * (unsigned int)(size / 3) * t * (JUMP_TICKS - t) /
               (JUMP_TICKS * JUMP_TICKS));
}

#endif
