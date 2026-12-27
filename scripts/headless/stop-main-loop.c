// What a computer with too much to do does to pipewire-pulse, on demand (sound.sh): its main thread stops, and its audio
// thread goes on. Loaded into it (LD_PRELOAD), it holds the main thread, on SIGUSR2, for as many ms as the file
// $LINEA_SOUND_STOP says. (SIGSTOP stops them both, and nothing is lost.)
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static const char *file;

static void stop(int signal) {
  (void)signal;
  int before = errno;
  char text[16] = {0};
  int from = open(file, O_RDONLY);
  if (from >= 0) {
    long ms = 0;
    if (read(from, text, sizeof text - 1) > 0)
      for (const char *c = text; *c >= '0' && *c <= '9'; c++) ms = ms * 10 + (*c - '0');
    close(from);
    struct timespec left = {ms / 1000, (ms % 1000) * 1000000L};
    while (nanosleep(&left, &left) != 0 && errno == EINTR) {}
  }
  errno = before;
}

__attribute__((constructor)) static void start(void) {
  file = getenv("LINEA_SOUND_STOP");
  if (!file) return;
  struct sigaction action;
  memset(&action, 0, sizeof action);
  action.sa_handler = stop;
  action.sa_flags = SA_RESTART;
  sigaction(SIGUSR2, &action, NULL);
}
