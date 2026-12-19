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
struct PetAction {
  int frame;
  unsigned int ticks;
  unsigned int randomTicks;
  unsigned int chance;
};
extern const struct PetAction pet_actions[STATE_COUNT];

typedef struct PetBehavior {
  int state;
  unsigned int ticksRemaining;
  unsigned int elapsedTicks;
  unsigned int randomState;
} PetBehavior;

/* src/rust/behavior.rs. Pointers refer to a single live object. Only init
   accepts uninitialized storage. Mutable objects are exclusive during calls. */
_Static_assert(sizeof(PetBehavior) == 16 && sizeof(struct PetAction) == 16, "behavior ABI");
void pet_behavior_init(PetBehavior* behavior, unsigned int seed, unsigned int initialWalkTicks);
void pet_behavior_begin(PetBehavior* behavior, int state);
void pet_behavior_tick(PetBehavior* behavior);
int pet_behavior_moves(const PetBehavior* behavior);
int pet_behavior_frame(const PetBehavior* behavior, int walkSlot);
int pet_behavior_jump_offset(const PetBehavior* behavior, int size);
unsigned int pet_behavior_timer(const PetBehavior* behavior, int speedIndex);

#endif
