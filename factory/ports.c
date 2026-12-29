// A test that asks for any free port gets one of ours, so the sandbox can open those few and keep every other service on this computer closed.
// It is a convenience and not the lock: sandbox.sb is what forbids the rest.
#include <arpa/inet.h>
#include <errno.h>
#include <stdlib.h>
#include <sys/socket.h>

static int ours(int s, const struct sockaddr *a, socklen_t n) {
  if (!a || n < sizeof(struct sockaddr_in) || a->sa_family != AF_INET) return bind(s, a, n);
  struct sockaddr_in in = *(const struct sockaddr_in *)a;
  if (in.sin_port) return bind(s, a, n);
  int r = -1;
  for (int i = 0; i < 1000 && r; i++) {
    in.sin_port = htons(FIRST + arc4random_uniform(COUNT));
    r = bind(s, (struct sockaddr *)&in, sizeof in);
    if (r && errno != EADDRINUSE) break;
  }
  return r;
}
__attribute__((used, section("__DATA,__interpose"))) static struct { const void *new, *old; } swap = { (const void *)ours, (const void *)bind };
